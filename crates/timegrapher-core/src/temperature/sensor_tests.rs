//! The sensor's own protocol, the look for one, and what a fault does, over
//! made-up ports.

use super::super::tests::dir;
use super::*;
use std::collections::BTreeMap;

/// What a made-up port does.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    /// Answers this.
    Reads(i16),
    BadSum,
    /// Another device: well formed, but not this address.
    Other,
    Silent,
    /// The first answer is lost.
    SecondTime(i16),
    Refused,
    Busy,
}

#[derive(Default)]
struct Made {
    ports: BTreeMap<u8, Does>,
    /// Each port opened, in order, and every byte sent.
    opened: Vec<u8>,
    sent: Vec<u8>,
    stands: Vec<ControllerKey>,
    /// The ports' speed isn't the one they were opened at.
    other_speed: bool,
}

#[derive(Clone, Default)]
struct MadePorts(Arc<Mutex<Made>>);

fn key(n: u8) -> ControllerKey {
    ControllerKey::UsbPort(format!("1-{n}"))
}

fn info(n: u8) -> ControllerInfo {
    ControllerInfo {
        port: format!("/dev/ttyUSB{n}"),
        key: key(n),
        product: None,
        usb_ids: Some((0x1a86, 0x7523)),
    }
}

impl MadePorts {
    fn set(&self, n: u8, does: Does) {
        self.0.lock().unwrap().ports.insert(n, does);
    }
    fn unplug(&self, n: u8) {
        self.0.lock().unwrap().ports.remove(&n);
    }
    fn opened(&self) -> Vec<u8> {
        std::mem::take(&mut self.0.lock().unwrap().opened)
    }
    /// What the port `n` answers `bytes`, asked for the `asks`th time.
    fn asked(&self, n: u8, asks: usize, bytes: &[u8]) -> io::Result<Vec<u8>> {
        let mut made = self.0.lock().unwrap();
        made.sent.extend(bytes);
        Ok(match made.ports.get(&n) {
            None => return Err(io::ErrorKind::BrokenPipe.into()),
            Some(_) if made.other_speed => Vec::new(),
            Some(Does::Reads(raw)) => answer(*raw),
            Some(Does::SecondTime(raw)) if asks > 1 => answer(*raw),
            Some(Does::BadSum) => [&answer(231)[..5], &[1, 2]].concat(),
            Some(Does::Other) => {
                let body = [2, 3, 2, 0, 231];
                [&body[..], &crc(&body)].concat()
            }
            Some(_) => Vec::new(),
        })
    }
}

impl Ports for MadePorts {
    fn list(&self) -> Vec<ControllerInfo> {
        self.0
            .lock()
            .unwrap()
            .ports
            .keys()
            .map(|n| info(*n))
            .collect()
    }
    fn open(&self, i: &ControllerInfo) -> Opened {
        let mut made = self.0.lock().unwrap();
        let n = (made.ports.keys().copied())
            .find(|n| info(*n) == *i)
            .unwrap();
        made.opened.push(n);
        made.other_speed = false;
        let fails = |kind| Err(serialport::Error::new(kind, "made up"));
        match made.ports[&n] {
            Does::Refused => fails(serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied)),
            Does::Busy => fails(serialport::ErrorKind::NoDevice),
            _ => {
                let (on, mut asks) = (self.clone(), 0);
                SimPort::opened(Box::new(move |bytes| {
                    asks += 1;
                    on.asked(n, asks, bytes)
                }))
            }
        }
    }
    fn stands(&self) -> Vec<ControllerKey> {
        self.0.lock().unwrap().stands.clone()
    }
}

type Made1 = (MadePorts, Reader<MadePorts>);

/// A reader over made-up ports, remembering the sensor on port `kept`.
fn reader(kept: Option<u8>, file: Option<PathBuf>) -> Made1 {
    let ports = MadePorts::default();
    let kept = kept.map(|n| Kept::of(&info(n)));
    let r = Reader::new(Sensor::default(), ports.clone(), kept, file);
    (ports, r)
}

fn readings(r: &Reader<MadePorts>) -> Vec<f64> {
    let all = r.sensor.read_since(0, SystemTime::now());
    all.iter().map(|r| r.c).collect()
}

/// The request and an answer, byte for byte as seen on the real sensor
/// (Michael 62 on #739), and the only bytes ever sent.
#[test]
fn it_asks_and_reads_as_seen_on_the_real_one() {
    let (ports, mut r) = reader(Some(0), None);
    assert_eq!(answer(231), [1, 3, 2, 0, 0xE7, 0xF8, 0x0E]);
    ports.set(0, Does::Reads(231));
    r.read();
    ports.set(0, Does::Reads(-55));
    r.read();
    assert_eq!(readings(&r), [23.1, -5.5]);
    let request = [1, 3, 0, 0, 0, 1, 0x84, 0x0A];
    let sent = ports.0.lock().unwrap().sent.clone();
    assert_eq!(sent, request.repeat(2));
    assert_eq!(ports.opened(), [0], "opened once");
}

/// No probe, a value no probe gives, a bad checksum, another device's
/// answer and none at all are no readings, and the next good one is.
#[test]
fn what_isnt_a_reading_is_none() {
    let (ports, mut r) = reader(Some(0), None);
    let out_of_range = [Does::Reads(1251), Does::Reads(-401)];
    let bad = [Does::Reads(0x7FFF), Does::BadSum, Does::Other, Does::Silent];
    for does in bad.into_iter().chain(out_of_range) {
        ports.set(0, does);
        r.read();
        assert_eq!(readings(&r), [0.0; 0]);
        assert_eq!(r.sensor.now().status, Status::Connected);
    }
    ports.set(0, Does::Reads(224));
    r.read();
    assert_eq!(readings(&r), [22.4]);
}

/// Unplugged it says so and gives nothing, and it is read again by itself
/// once back, in the same port alone.
#[test]
fn unplugged_and_back() {
    let (ports, mut r) = reader(Some(3), None);
    r.read();
    assert_eq!(r.sensor.now().status, Status::Unplugged, "not there yet");
    ports.set(3, Does::Reads(224));
    for _ in 0..5 {
        r.read();
    }
    let now = r.sensor.now();
    assert_eq!((now.status, now.c), (Status::Connected, Some(22.4)));
    assert_eq!(now.row().unwrap(), "USB Sensor · 22.4 °C");
    ports.unplug(3);
    ports.set(4, Does::Reads(300));
    r.read();
    let now = r.sensor.now();
    assert_eq!((now.status, now.c), (Status::Unplugged, None));
    assert_eq!(now.why_none(), Some("Temperature sensor unplugged"));
    assert_eq!(now.row().unwrap(), "USB Sensor · \u{2014}");
    ports.set(3, Does::Reads(230));
    r.read();
    assert_eq!(r.sensor.now().status, Status::Connected);
    assert_eq!(*readings(&r).last().unwrap(), 23.0);
    assert_eq!(ports.opened(), [3, 3], "never the other port");
}

/// Another program that opens the sensor's port at a speed of its own leaves
/// it so for every program, and the sensor silent (seen on the real one): its
/// port is opened anew, which sets the speed, and it is read again by itself.
#[test]
fn a_port_whose_speed_was_changed_is_read_again() {
    let (ports, mut r) = reader(Some(0), None);
    ports.set(0, Does::Reads(224));
    r.read();
    ports.0.lock().unwrap().other_speed = true;
    r.read();
    assert_eq!(readings(&r), [22.4], "silent");
    ports.set(0, Does::Reads(230));
    r.read();
    assert_eq!(readings(&r), [22.4, 23.0]);
    assert_eq!(r.sensor.now().status, Status::Connected);
    assert_eq!(ports.opened(), [0, 0]);
}

/// A port that doesn't open says why: Linux refusing it, or not.
#[test]
fn a_port_that_doesnt_open_says_why() {
    let (ports, mut r) = reader(Some(0), None);
    ports.set(0, Does::Refused);
    r.read();
    let refused = match cfg!(target_os = "linux") {
        true => Status::Refused,
        false => Status::NotOpened,
    };
    assert_eq!(r.sensor.now().status, refused);
    ports.set(0, Does::Busy);
    r.read();
    assert_eq!(r.sensor.now().status, Status::NotOpened);
    ports.set(0, Does::Reads(224));
    r.read();
    assert_eq!(readings(&r), [22.4]);
}

/// The live figure is the median of the last 10 s, from five readings on:
/// a stray one never shows, nor does one read before.
#[test]
fn the_live_figure_is_the_last_10_seconds() {
    let s = Sensor::default();
    let from = SystemTime::now();
    let at = |t: u64| from + Duration::from_secs(t);
    s.set_status(Status::Connected);
    for t in 1..=4 {
        s.take(at(t), 22.4);
    }
    assert_eq!(s.now_at(at(4)).c, None);
    let none = "No reading from the temperature sensor in the last 10 s";
    assert_eq!(s.now_at(at(4)).why_none(), Some(none));
    s.take(at(5), 85.0);
    assert_eq!(s.now_at(at(5)).c, Some(22.4));
    assert_eq!(s.now_at(at(11)).c, None, "four are left");
    for t in 20..30 {
        s.take(at(t), 23.0 + (t % 2) as f64 / 10.0);
    }
    assert_eq!(s.now_at(at(29)).c, Some(23.1), "23.05, to a tenth");
}

/// A look asks each port that isn't a stand's, takes the first that
/// answers as a sensor does, remembers it, and opens it alone at the next
/// start; the look for stands leaves it out.
#[test]
fn a_look_finds_the_one_that_answers_and_remembers_it() {
    let file = dir("sensor-found").join("settings").join(KEPT_FILE);
    let (ports, mut r) = reader(None, Some(file.clone()));
    r.read();
    assert_eq!(r.sensor.now(), Now::default(), "nothing before a look");
    ports.set(0, Does::Reads(10));
    ports.set(1, Does::Reads(20));
    ports.set(2, Does::Silent);
    ports.set(3, Does::Reads(0x7FFF));
    ports.set(4, Does::Busy);
    ports.set(5, Does::SecondTime(224));
    ports.0.lock().unwrap().stands = vec![key(0)];
    r.look(&[StandId::new(key(1), 1, 2)]);
    assert_eq!(ports.opened(), [2, 3, 4, 5], "never a stand's");
    assert_eq!(readings(&r), [22.4]);
    let now = r.sensor.now();
    assert_eq!((now.status, now.none_found), (Status::Connected, false));
    assert_eq!(now.not_kept, None);
    r.read();
    assert_eq!(ports.opened(), [0; 0], "read on through the same opening");

    let kept = Kept::read_at(&file).expect("remembered");
    let mut left: Vec<_> = (0..=5).map(info).collect();
    Kept::left_out(Some(&kept), &mut left);
    assert_eq!(left, (0..5).map(info).collect::<Vec<_>>());
    let mut another = vec![ControllerInfo {
        usb_ids: Some((0x1a86, 0x55d3)),
        ..info(5)
    }];
    Kept::left_out(Some(&kept), &mut another);
    assert_eq!(another.len(), 1, "another kind of board put there");
    let _ = std::fs::remove_dir_all(file.ancestors().nth(2).unwrap());
}

/// A look that finds none says so. One remembered and unplugged stays
/// remembered; one there that doesn't answer is forgotten, so a stand put
/// in its port is found.
#[test]
fn a_look_that_finds_none() {
    let file = dir("sensor-none").join(KEPT_FILE);
    let (ports, mut r) = reader(Some(0), Some(file.clone()));
    r.remember(&Kept::of(&info(0))).unwrap();
    ports.set(1, Does::Silent);
    r.look(&[]);
    assert!(r.sensor.now().none_found);
    assert!(file.exists(), "unplugged");
    ports.set(0, Does::Silent);
    r.look(&[]);
    assert_eq!(ports.opened(), [1, 0, 1], "the one remembered first");
    assert!(r.sensor.now().none_found);
    assert_eq!(r.sensor.now().status, Status::NotFound);
    assert!(!file.exists());
    r.read();
    assert_eq!(ports.opened(), [0; 0]);
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

/// The one remembered that answers with no probe on it is the sensor still:
/// it stays remembered, and is read once the probe is back.
#[test]
fn a_look_keeps_the_one_with_no_probe() {
    let file = dir("sensor-no-probe").join(KEPT_FILE);
    let (ports, mut r) = reader(Some(0), Some(file.clone()));
    r.remember(&Kept::of(&info(0))).unwrap();
    ports.set(0, Does::Reads(0x7FFF));
    r.look(&[]);
    assert!(r.sensor.now().none_found);
    assert!(file.exists());
    ports.set(0, Does::Reads(224));
    r.read();
    assert_eq!(readings(&r), [22.4]);
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

/// Where Linux refused a port and no other answered, the person is told
/// what to do about it.
#[cfg(target_os = "linux")]
#[test]
fn a_look_refused_says_so() {
    let (ports, mut r) = reader(None, None);
    ports.set(0, Does::Refused);
    ports.set(1, Does::Silent);
    r.look(&[]);
    let now = r.sensor.now();
    assert_eq!((now.status, now.none_found), (Status::Refused, true));
    assert!(now.why_none().unwrap().contains("dialout"));
    ports.set(1, Does::Reads(224));
    r.look(&[]);
    assert_eq!(r.sensor.now().status, Status::Connected);
    let why = r.sensor.now().not_kept.unwrap();
    assert!(
        why.ends_with("next time: there is no settings folder."),
        "{why}"
    );
}

/// The simulated sensor answers what its file says each time.
#[test]
fn the_simulated_one_says_what_its_file_does() {
    let d = dir("sensor-sim");
    let file = d.join("says");
    let listed = || SimProbe::plugged_in(Some(file.clone().into())).is_some();
    assert!(!listed(), "no file");
    assert!(SimProbe::plugged_in(None).is_none());
    std::fs::write(&file, "22.4\n").unwrap();
    assert!(listed());
    let mut port = SimProbe::open(file.clone()).unwrap();
    assert_eq!(ask(&mut port).unwrap(), Some(22.4));
    std::fs::write(&file, "none").unwrap();
    assert_eq!(ask(&mut port).unwrap(), None);
    let fails = [
        ("bad", io::ErrorKind::InvalidData),
        ("silent", io::ErrorKind::TimedOut),
        ("unplugged", io::ErrorKind::BrokenPipe),
    ];
    for (word, kind) in fails {
        std::fs::write(&file, word).unwrap();
        assert_eq!(ask(&mut port).unwrap_err().kind(), kind, "{word}");
    }
    std::fs::write(&file, "refused").unwrap();
    assert!(SimProbe::open(file.clone()).is_err());
    let _ = std::fs::remove_dir_all(d);
}
