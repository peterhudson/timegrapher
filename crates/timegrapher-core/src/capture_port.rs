//! A microphone kept by where it is plugged in (#3220).
//!
//! A station keeps its microphone by input id, so the one it had is
//! opened again after a restart. On macOS the id is the device's
//! CoreAudio UID and on Windows its endpoint id, which already tell two
//! identical USB microphones apart: by serial number, or by USB port where
//! there is none. On Linux the id names the ALSA card (`hw:CARD=Device`,
//! `hw:CARD=Device_1`), and cards are named in the order they were
//! plugged in, so six identical "USB PnP Sound Device" microphones can
//! swap names after a restart. Here a USB card's input is kept by its
//! USB port path instead: `alsa:usb:1-2.3,DEV=0` for device 0 of the card
//! in port 3 of the hub in port 2 of bus 1, read from sysfs.
//!
//! A kept id of the old kind, the card's name, can't be told from a
//! twin's: [`kept_mic_sure`] says so, and the pairing asks for a Check
//! rather than trust it (#3220, "Sure and unsure").

use super::{card_of, hw_parts, InputDevice};
use std::path::{Path, PathBuf};

/// How a kept id starts when it names a USB card by its port path.
const USB_PREFIX: &str = "alsa:usb:";

/// The id to keep for the input `id`: on Linux, a direct input (`hw:`)
/// of a USB sound card by the card's USB port path; any other id as it
/// is. [`super::find`] opens either kind.
pub fn kept_id(id: &str) -> String {
    if cfg!(target_os = "linux") {
        kept_id_in(Path::new("/sys"), id)
    } else {
        id.to_string()
    }
}

/// Whether the microphone kept as `kept` is kept by a USB port path, and
/// so surely the one in it.
pub fn kept_by_port(kept: &str) -> bool {
    kept.starts_with(USB_PREFIX)
}

/// The USB port the input `id` is plugged in, as [`kept_id`] writes it;
/// None for one on no USB port, and on macOS and Windows.
pub fn usb_port(id: &str) -> Option<String> {
    Some(kept_id(id)).filter(|port| kept_by_port(port))
}

/// [`kept_id`] with sysfs at `sys`.
pub(super) fn kept_id_in(sys: &Path, id: &str) -> String {
    let Some((card, dev)) = hw_parts(id) else {
        return id.to_string();
    };
    match card_port(sys, &card) {
        Some(port) => format!("{USB_PREFIX}{port},DEV={dev}"),
        None => id.to_string(),
    }
}

/// The direct input (`alsa:hw:CARD=…`) that the USB port path `kept`
/// ([`kept_id`]) stands for now, by its card's name, for a build that
/// reads no port path (v1.2, #4017). None for any other id, and while
/// nothing is plugged in there.
pub fn card_id(kept: &str) -> Option<String> {
    card_id_in(Path::new("/sys"), kept)
}

/// [`card_id`] with sysfs at `sys`.
fn card_id_in(sys: &Path, kept: &str) -> Option<String> {
    let (port, dev) = kept.strip_prefix(USB_PREFIX)?.split_once(",DEV=")?;
    let dir = cards(sys)
        .find(|(_, dir)| port_of(dir).as_deref() == Some(port))?
        .1;
    Some(format!("alsa:hw:CARD={},DEV={dev}", card_name(&dir)?))
}

/// The ALSA cards sysfs lists, each its number and its directory.
fn cards(sys: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    let listed = std::fs::read_dir(sys.join("class/sound"));
    listed.into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_str()?.strip_prefix("card")?.to_string();
        Some((n, e.path()))
    })
}

/// The name of the card at `dir`: `Device_1`.
fn card_name(dir: &Path) -> Option<String> {
    let name = std::fs::read_to_string(dir.join("id")).ok()?;
    Some(name.trim().to_string()).filter(|n| !n.is_empty())
}

/// The USB port path of the ALSA card `card` (its name, `Device_1`, or
/// its number, `1`), as sysfs gives it ([`port_of`]). None for a card
/// that isn't there.
fn card_port(sys: &Path, card: &str) -> Option<String> {
    let named = |dir: &Path| card_name(dir).as_deref() == Some(card);
    port_of(&cards(sys).find(|(n, dir)| n == card || named(dir))?.1)
}

/// The USB port path of the card at `dir`: the USB interface the card's
/// device is (`1-2.3:1.0`) without its configuration and interface.
/// None for a card that isn't on USB (built-in sound is on PCI).
fn port_of(dir: &Path) -> Option<String> {
    let link = std::fs::read_link(dir.join("device")).ok()?;
    let interface = link.file_name()?.to_str()?;
    let (port, _) = interface.split_once(':')?;
    usb_port_path(port).then(|| port.to_string())
}

/// Whether `s` is a USB port path: a bus number, a dash, and port numbers
/// joined by dots (`1-2`, `3-1.4.2`). A PCI address (`0000:00:1f.3`) is not.
pub(crate) fn usb_port_path(s: &str) -> bool {
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    s.split_once('-')
        .is_some_and(|(bus, ports)| digits(bus) && ports.split('.').all(digits))
}

/// The input of `devices` the kept id `kept` names: the one with that
/// id, or, for a kept USB port path, the one whose `key` ([`kept_id`]) it
/// is now, whatever the card is named this time.
fn kept_input_by<'a>(
    devices: &'a [InputDevice],
    kept: &str,
    key: impl Fn(&str) -> String,
) -> Option<&'a InputDevice> {
    devices.iter().find(|d| is_kept_by(&d.id, kept, &key))
}

/// Whether the input `id` is the one kept as `kept` ([`kept_input`]).
#[cfg_attr(not(feature = "capture"), allow(dead_code))]
pub(super) fn is_kept(id: &str, kept: &str) -> bool {
    is_kept_by(id, kept, kept_id)
}

fn is_kept_by(id: &str, kept: &str, key: impl Fn(&str) -> String) -> bool {
    id == kept || (kept.starts_with(USB_PREFIX) && key(id) == kept)
}

/// Whether the microphone kept as `kept` is surely the one listed in
/// `devices` under it (#3220), given the ids `others` the other stations
/// keep. Unsure where it is kept by a Linux card's name, in a `hw:` id or
/// any other that names a card (`plughw:`, #3630), that finds a USB
/// card now, or by a card's number (names of USB cards and all numbers
/// follow plug order), while another input offered has its name or
/// is a USB card whose name differs by its number alone (`Device_1`), or
/// another station keeps a card, by name, number or USB port path,
/// plugged in or not: that card may hold this one's name now (Norm 224
/// on #3227). A built-in card kept by its name (`hw:CARD=PCH`) is sure. Unsure too where
/// two inputs listed share the id (two microphones that report one serial
/// number). Any other kept id, a USB port path, a macOS UID or a Windows
/// endpoint id, is sure; so is one not listed now, which is missing, not
/// in doubt.
pub fn kept_mic_sure(devices: &[InputDevice], kept: &str, others: &[&str]) -> bool {
    kept_mic_sure_by(devices, kept, others, kept_id)
}

fn kept_mic_sure_by(
    devices: &[InputDevice],
    kept: &str,
    others: &[&str],
    key: impl Fn(&str) -> String,
) -> bool {
    let Some(d) = kept_input_by(devices, kept, &key) else {
        return true;
    };
    let shared = devices.iter().filter(|o| o.id == d.id).count() > 1;
    // A card's name is in doubt only when it finds a USB card now: ALSA
    // names a PCI card from its driver (`PCH`), which no USB mic can take.
    // A card's number is handed out in probe order across both, so it is
    // in doubt whatever it finds (Norm 224 on #3227).
    let by_card = card_of(kept).is_some_and(|card| {
        let by_number = card.bytes().all(|b| b.is_ascii_digit());
        // Only a `hw:` id has a USB port key, so the card is asked for by one.
        let usb = || key(&format!("alsa:hw:CARD={card},DEV=0")).starts_with(USB_PREFIX);
        let twin = |o: &InputDevice| {
            card_of(&o.id).is_some_and(|c| {
                !by_number
                    && alike(c, card)
                    && key(&format!("alsa:hw:CARD={c},DEV=0")).starts_with(USB_PREFIX)
            })
        };
        (by_number || usb())
            && (named_twice(devices, &d.name)
                || devices.iter().any(twin)
                || others
                    .iter()
                    .any(|o| *o != kept && (card_of(o).is_some() || o.starts_with(USB_PREFIX))))
    });
    !shared && !by_card
}

/// What ALSA made a USB card's name from, the last word of its product's,
/// without the number that tells it from others with that word: `Device`
/// of `Device_1`. Cards of one stem, different models or not, have their
/// names in plug order (#3835).
fn card_stem(card: &str) -> &str {
    let bare = card.trim_end_matches(|c: char| c.is_ascii_digit());
    match bare.strip_suffix('_') {
        Some(stem) if bare.len() < card.len() => stem,
        _ => card,
    }
}

/// Whether two cards can have each other's name.
fn alike(a: &str, b: &str) -> bool {
    a != b && card_stem(a) == card_stem(b)
}

/// Whether `id` names its card, and none of `listed` is another card that
/// can have its name after a restart.
pub fn only_card(id: &str, listed: &[&str]) -> bool {
    card_of(id).is_some_and(|card| {
        !card.bytes().all(|b| b.is_ascii_digit())
            && !listed
                .iter()
                .filter_map(|o| card_of(o))
                .any(|c| alike(c, card))
    })
}

/// Whether two inputs offered ([`super::choices`]) are named `name`. ALSA
/// lists one card by its name and its number; only one of the two is
/// offered, so a card never counts as its own twin (Max 153 on #3227).
fn named_twice(devices: &[InputDevice], name: &str) -> bool {
    let offered = super::choices(devices);
    let named = |c: &&super::InputChoice| devices.iter().any(|d| d.id == c.id && d.name == name);
    offered.iter().filter(named).count() > 1
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn dev(id: &str, name: &str) -> InputDevice {
        InputDevice {
            id: id.into(),
            name: name.into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        }
    }

    /// A sysfs with each card `(number, name, interface)`.
    fn sysfs(tag: &str, cards: &[(u32, &str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "otg-sysfs-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        for (n, name, interface) in cards {
            let card = root.join(format!("class/sound/card{n}"));
            std::fs::create_dir_all(&card).unwrap();
            std::fs::write(card.join("id"), format!("{name}\n")).unwrap();
            let target = format!("../../../devices/pci0000:00/0000:00:14.0/usb1/{interface}");
            symlink(target, card.join("device")).unwrap();
        }
        root
    }

    const PNP: &str = "USB PnP Sound Device, USB Audio";

    /// Two identical USB microphones: an id that names a card by any other
    /// form than `hw:` is unsure too, as the card's name may be the
    /// twin's after a restart (#3630). It is sure for a microphone with no
    /// twin and for built-in sound.
    #[test]
    fn any_id_that_names_a_twins_card_is_unsure() {
        let sys = sysfs(
            "plugins",
            &[
                (0, "PCH", "0000:00:1f.3"),
                (1, "Device", "1-2:1.0"),
                (2, "Device_1", "1-3:1.0"),
            ],
        );
        let key = |id: &str| kept_id_in(&sys, id);
        let pch = "HDA Intel PCH, ALC897 Analog";
        for form in [
            "plughw:CARD=#,DEV=0",
            "sysdefault:CARD=#",
            "front:CARD=#,DEV=0",
            "dsnoop:CARD=#,DEV=0",
        ] {
            let id = |card: &str| format!("alsa:{}", form.replace('#', card));
            let devices = [
                dev("alsa:hw:CARD=PCH,DEV=0", pch),
                dev(&id("PCH"), pch),
                dev("alsa:hw:CARD=Device,DEV=0", PNP),
                dev(&id("Device"), PNP),
                dev("alsa:hw:CARD=Device_1,DEV=0", PNP),
                dev(&id("Device_1"), PNP),
            ];
            let sure = |n: usize, card: &str| kept_mic_sure_by(&devices[..n], &id(card), &[], key);
            assert!(!sure(6, "Device"), "{form}");
            assert!(!sure(6, "Device_1"), "{form}");
            assert!(sure(4, "Device"), "{form}: no twin");
            assert!(sure(6, "PCH"), "{form}: built in");
            // Another station's card is in doubt by this form as by `hw:`.
            let other = id("Device_1");
            assert!(!kept_mic_sure_by(
                &devices[..4],
                "alsa:hw:CARD=Device,DEV=0",
                &[&other],
                key
            ));
        }
        let _ = std::fs::remove_dir_all(&sys);
    }

    /// Two USB microphones of different models can have card names made
    /// from one word, given in plug order: each is unsure, by any id that
    /// names its card, while the other is listed (#3835).
    #[test]
    fn a_card_named_alike_of_another_model_leaves_it_unsure() {
        let sys = sysfs(
            "stems",
            &[
                (1, "Device", "1-2:1.0"),
                (2, "Device_1", "1-3:1.0"),
                (3, "Pro_2x2", "1-4:1.0"),
            ],
        );
        let key = |id: &str| kept_id_in(&sys, id);
        let devices = [
            dev("alsa:hw:CARD=Device,DEV=0", PNP),
            dev("alsa:hw:CARD=Pro_2x2,DEV=0", "Pro 2x2, USB Audio"),
            dev("alsa:sysdefault:CARD=Device", "Default Audio Device"),
            dev("alsa:hw:CARD=Device_1,DEV=0", "USB Audio Device, USB Audio"),
        ];
        let sure = |n: usize, id: &str| kept_mic_sure_by(&devices[..n], id, &[], key);
        for id in ["alsa:hw:CARD=Device,DEV=0", "alsa:sysdefault:CARD=Device"] {
            assert!(!sure(4, id), "{id}");
            assert!(sure(3, id), "{id}: no other card of its name");
        }
        assert!(!sure(4, "alsa:hw:CARD=Device_1,DEV=0"));
        assert!(sure(4, "alsa:hw:CARD=Pro_2x2,DEV=0"));
        let _ = std::fs::remove_dir_all(&sys);
    }

    #[test]
    fn a_card_is_the_only_one_of_its_name() {
        let id = |card: &str| format!("alsa:hw:CARD={card},DEV=0");
        let [device, twin, pch, one] = ["Device", "Device_1", "PCH", "1"].map(id);
        assert!(only_card(&device, &[&device, &pch, &one, "alsa:default"]));
        assert!(!only_card(&device, &[&device, &twin]));
        assert!(!only_card(&twin, &[&device, &twin]));
        assert!(!only_card(&one, &[&one]), "a number follows plug order");
        assert!(!only_card("alsa:default", &[]));
    }

    /// The card in a USB port is kept by that port, by its name or its
    /// number; built-in sound, and any id but `hw:`, as it is.
    #[test]
    fn a_usb_card_is_kept_by_its_port() {
        let sys = sysfs(
            "kept",
            &[(0, "PCH", "0000:00:1f.3"), (1, "Device", "1-2.3:1.0")],
        );
        let k = |id| kept_id_in(&sys, id);
        assert_eq!(k("alsa:hw:CARD=Device,DEV=0"), "alsa:usb:1-2.3,DEV=0");
        assert_eq!(k("alsa:hw:CARD=1,DEV=1"), "alsa:usb:1-2.3,DEV=1");
        assert_eq!(k("alsa:hw:CARD=PCH,DEV=0"), "alsa:hw:CARD=PCH,DEV=0");
        assert_eq!(k("alsa:hw:CARD=Gone,DEV=0"), "alsa:hw:CARD=Gone,DEV=0");
        assert_eq!(k("alsa:default"), "alsa:default");
        assert_eq!(
            k("alsa:plughw:CARD=Device,DEV=0"),
            "alsa:plughw:CARD=Device,DEV=0"
        );
        let _ = std::fs::remove_dir_all(&sys);
    }

    /// A port path is given back as the card in that port now, its device
    /// kept, to a build that reads no port path (#4017).
    #[test]
    fn a_port_path_names_the_card_in_it_now() {
        let sys = sysfs(
            "card",
            &[
                (0, "PCH", "0000:00:1f.3"),
                (1, "Device", "1-2.3:1.0"),
                (2, "Device_1", "1-2:1.0"),
            ],
        );
        for id in ["alsa:hw:CARD=Device,DEV=1", "alsa:hw:CARD=Device_1,DEV=0"] {
            let kept = kept_id_in(&sys, id);
            assert!(kept.starts_with(USB_PREFIX), "{kept}");
            assert_eq!(card_id_in(&sys, &kept).as_deref(), Some(id));
        }
        for id in [
            "alsa:usb:1-4,DEV=0",
            "alsa:default",
            "alsa:hw:CARD=PCH,DEV=0",
        ] {
            assert_eq!(card_id_in(&sys, id), None, "{id}");
        }
        let _ = std::fs::remove_dir_all(&sys);
    }

    #[test]
    fn port_paths_are_told_from_pci_addresses() {
        for yes in ["1-2", "3-1.4.2", "10-11"] {
            assert!(usb_port_path(yes), "{yes}");
        }
        for no in ["0000", "1-", "-2", "1-2.", "usb1", "1-2a", ""] {
            assert!(!usb_port_path(no), "{no}");
        }
    }

    /// Two identical microphones whose card names swap after a restart
    /// (they were found in the other order): each kept port path still
    /// finds the microphone in that port, and both are sure.
    #[test]
    fn twin_mics_kept_by_port_survive_a_reordered_enumeration() {
        let before = sysfs(
            "before",
            &[(1, "Device", "1-2:1.0"), (2, "Device_1", "1-3:1.0")],
        );
        let after = sysfs(
            "after",
            &[(1, "Device", "1-3:1.0"), (2, "Device_1", "1-2:1.0")],
        );
        let devices = [
            dev("alsa:hw:CARD=Device,DEV=0", PNP),
            dev("alsa:hw:CARD=Device_1,DEV=0", PNP),
        ];
        let kept_in_2 = kept_id_in(&before, "alsa:hw:CARD=Device,DEV=0");
        assert_eq!(kept_in_2, "alsa:usb:1-2,DEV=0");
        let key = |id: &str| kept_id_in(&after, id);
        let found = kept_input_by(&devices, &kept_in_2, key).unwrap();
        assert_eq!(found.id, "alsa:hw:CARD=Device_1,DEV=0");
        assert!(kept_mic_sure_by(&devices, &kept_in_2, &[], key));
        // The old kind of id now names the microphone in the other port.
        let old = kept_input_by(&devices, "alsa:hw:CARD=Device,DEV=0", key).unwrap();
        assert_ne!(key(&old.id), kept_in_2);
        let _ = std::fs::remove_dir_all(&before);
        let _ = std::fs::remove_dir_all(&after);
    }

    /// A microphone kept by a Linux card's name that finds a USB card is
    /// unsure while a twin is offered, or while another station keeps a
    /// card, plugged in or not (Norm 224 on #3227: that station's mic may
    /// hold this name now); alone it is sure. A built-in card kept by name
    /// is sure; one kept by number is in doubt whatever it finds. Ids of
    /// other kinds, and a microphone not listed, are sure.
    #[test]
    fn a_card_name_with_a_twin_is_unsure() {
        // The PnP mics are USB cards; PCH (card 0) is built in.
        let key = |id: &str| match hw_parts(id) {
            Some((card, dev)) if card != "PCH" && card != "0" => {
                format!("{USB_PREFIX}port-{card},DEV={dev}")
            }
            _ => id.to_string(),
        };
        let sure = |devices: &[InputDevice], kept: &str, others: &[&str]| {
            kept_mic_sure_by(devices, kept, others, key)
        };
        let (a, b) = ("alsa:hw:CARD=Device,DEV=0", "alsa:hw:CARD=Device_1,DEV=0");
        let twins = [dev(a, PNP), dev(b, PNP)];
        assert!(!sure(&twins, a, &[]));
        assert!(!sure(&twins, b, &[]));
        assert!(sure(&twins[..1], a, &[]));
        // Only B's mic plugged in, named `Device` now: A's kept name finds
        // it, and B's kept card makes that unsure.
        assert!(!sure(&twins[..1], a, &[b]));
        // B has had its Check and keeps its port path: still unsure
        // (Norm 224 at 3d54c81). Its own id, the default or a macOS UID
        // kept elsewhere leave A sure.
        assert!(!sure(&twins[..1], a, &["alsa:usb:1-3,DEV=0"]));
        assert!(sure(
            &twins[..1],
            a,
            &[a, "alsa:default", "AppleUSBAudioEngine:x:1"]
        ));
        assert!(sure(&twins, "alsa:hw:CARD=Device_2,DEV=0", &[]));
        // One card listed by its name and its number is no twin of
        // itself, kept either way; its number is in doubt beside another
        // station's card, as its name is (Max 153 on #3227).
        let pch = "HDA Intel PCH, ALC897 Analog";
        let one = [
            dev("alsa:hw:CARD=PCH,DEV=0", pch),
            dev("alsa:hw:CARD=0,DEV=0", pch),
        ];
        assert!(sure(&one, "alsa:hw:CARD=PCH,DEV=0", &[]));
        assert!(sure(&one, "alsa:hw:CARD=0,DEV=0", &[]));
        assert!(!sure(&one, "alsa:hw:CARD=0,DEV=0", &[b]));
        // The built-in line-in kept by its name, beside a USB station:
        // sure, so it is never asked again (Vernon 324 on #3227).
        assert!(sure(
            &one,
            "alsa:hw:CARD=PCH,DEV=0",
            &["alsa:usb:1-3,DEV=0"]
        ));
        assert!(sure(&one, "alsa:hw:CARD=PCH,DEV=0", &[b]));
        // A USB mic kept as card 1 that now finds the built-in card at 1,
        // beside another station: unsure (Norm 224).
        let pci_at_1 = [dev("alsa:hw:CARD=1,DEV=0", pch)];
        let pci = |id: &str| id.to_string();
        assert!(!kept_mic_sure_by(
            &pci_at_1,
            "alsa:hw:CARD=1,DEV=0",
            &[b],
            pci
        ));
        assert!(!kept_mic_sure_by(
            &pci_at_1,
            "alsa:hw:CARD=1,DEV=0",
            &["alsa:usb:1-3,DEV=0"],
            pci
        ));
        // Card 0 that now finds a USB mic, beside another station: unsure.
        let usb_at_0 = [dev("alsa:hw:CARD=0,DEV=0", PNP)];
        let usb0 = |id: &str| format!("{USB_PREFIX}1-2,{id}");
        assert!(!kept_mic_sure_by(
            &usb_at_0,
            "alsa:hw:CARD=0,DEV=0",
            &[b],
            usb0
        ));
        let numbered = [
            dev("alsa:hw:CARD=1,DEV=0", PNP),
            dev("alsa:hw:CARD=2,DEV=0", PNP),
        ];
        assert!(!sure(&numbered, "alsa:hw:CARD=1,DEV=0", &[]));
        let other = [
            dev(a, PNP),
            dev("alsa:hw:CARD=PCH,DEV=0", "HDA Intel PCH, ALC897 Analog"),
        ];
        assert!(sure(&other, a, &[]));
        // A port path is sure beside any other station's card.
        let usb = [dev("alsa:usb:1-2,DEV=0", PNP)];
        assert!(sure(&usb, "alsa:usb:1-2,DEV=0", &[b]));
        // Two identical microphones on macOS: their UIDs differ by port.
        let mac = [
            dev("AppleUSBAudioEngine:Unknown:USB PnP:14200000:1", "USB PnP"),
            dev("AppleUSBAudioEngine:Unknown:USB PnP:14300000:1", "USB PnP"),
        ];
        assert!(sure(&mac, &mac[0].id, &[&mac[1].id]));
        // Two that report one serial number share an id: unsure.
        let same = [mac[0].clone(), mac[0].clone()];
        assert!(!sure(&same, &mac[0].id, &[]));
    }
}
