//! Listing controllers and the simulated ones.

use super::*;
use crate::stand::feetech::{Bus, Torque};
use serialport::{SerialPortInfo, SerialPortType, UsbPortInfo};

fn usb(port: &str, serial: Option<&str>) -> SerialPortInfo {
    SerialPortInfo {
        port_name: port.to_string(),
        port_type: SerialPortType::UsbPort(UsbPortInfo {
            vid: 0x1a86,
            pid: 0x55d3,
            serial_number: serial.map(str::to_string),
            manufacturer: None,
            product: Some("USB Single Serial".to_string()),
        }),
    }
}

fn other(port: &str, kind: SerialPortType) -> SerialPortInfo {
    SerialPortInfo {
        port_name: port.to_string(),
        port_type: kind,
    }
}

#[test]
fn a_board_is_known_by_its_serial_number_else_its_port() {
    let found = usb_controllers(vec![
        usb("/dev/ttyACM0", Some("5A7B012345")),
        usb("/dev/ttyACM1", None),
        usb("/dev/ttyACM2", Some("   ")),
    ]);
    let keys: Vec<_> = found.iter().map(|c| c.key.clone()).collect();
    assert_eq!(
        keys,
        vec![
            ControllerKey::Serial("5A7B012345".into()),
            ControllerKey::Port("/dev/ttyACM1".into()),
            ControllerKey::Port("/dev/ttyACM2".into()),
        ]
    );
    assert_eq!(found[0].port, "/dev/ttyACM0");
    assert_eq!(found[0].usb_ids, Some((0x1a86, 0x55d3)));
    assert_eq!(found[0].product.as_deref(), Some("USB Single Serial"));
}

#[test]
fn ports_that_are_not_usb_are_left_out() {
    let found = usb_controllers(vec![
        other("/dev/ttyS0", SerialPortType::PciPort),
        other("COM3", SerialPortType::BluetoothPort),
        other("/dev/ttyS1", SerialPortType::Unknown),
        usb("COM7", Some("A1")),
    ]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].port, "COM7");
}

#[test]
fn one_board_listed_twice_is_one_controller_on_its_cu_port() {
    for order in [
        ["/dev/tty.usbmodem5A7B", "/dev/cu.usbmodem5A7B"],
        ["/dev/cu.usbmodem5A7B", "/dev/tty.usbmodem5A7B"],
    ] {
        // With a serial number and with none (#3631).
        for serial in [Some("5A7B"), None] {
            let found = usb_controllers(order.iter().map(|p| usb(p, serial)).collect());
            assert_eq!(found.len(), 1, "{order:?} {serial:?}");
            assert_eq!(
                found[0].port, "/dev/cu.usbmodem5A7B",
                "{order:?} {serial:?}"
            );
        }
    }
    // Two boards with no serial number are two controllers.
    let two = usb_controllers(vec![usb("/dev/ttyUSB0", None), usb("/dev/ttyUSB1", None)]);
    assert_eq!(two.len(), 2);
}

#[test]
fn otg_sim_stand_asks_for_a_count_of_simulated_controllers() {
    assert_eq!(sim_count(None), 0);
    assert_eq!(sim_count(Some("")), 0);
    assert_eq!(sim_count(Some("  ")), 0);
    assert_eq!(sim_count(Some("1")), 1);
    assert_eq!(sim_count(Some(" 3 ")), 3);
    assert_eq!(sim_count(Some("8")), MAX_SIM_CONTROLLERS);
    // Anything else set asks for one.
    assert_eq!(sim_count(Some("yes")), 1);
    assert_eq!(sim_count(Some("0")), 1);
    assert_eq!(sim_count(Some("9")), 1);
}

#[test]
fn simulated_controllers_are_numbered_from_one() {
    let sims = sim_controllers(2);
    assert_eq!(sims[0].key, ControllerKey::Sim(1));
    assert_eq!(sims[1].port, "sim:2");
    assert!(sims.iter().all(|c| c.usb_ids.is_none()));
}

#[test]
fn a_simulated_controller_not_asked_for_does_not_open() {
    let info = ControllerInfo {
        port: "sim:99".into(),
        key: ControllerKey::Sim(99),
        product: None,
        usb_ids: None,
    };
    assert!(matches!(open(&info), Err(PortError::NoSim(99))));
}

#[test]
fn a_simulated_stand_keeps_where_it_was_moved_between_openings() {
    // Number 6 is this test's alone.
    let mut first = Bus::new(sim_stream(6, false));
    assert_eq!(first.present_position(SIM_ROTATION_ID).unwrap().value, 2048);
    assert!(first.ping(SIM_TILT_ID).unwrap().is_some());
    first.set_torque(SIM_ROTATION_ID, Torque::On).unwrap();
    first.set_goal_position(SIM_ROTATION_ID, 1500).unwrap();
    drop(first);
    let mut second = Bus::new(sim_stream(6, false));
    assert_eq!(
        second.present_position(SIM_ROTATION_ID).unwrap().value,
        1500
    );
}

#[test]
fn the_bus_runs_at_the_factory_rate() {
    // The ST table, address 6: code 0, the factory value, is 1000000.
    assert_eq!(BUS_BAUD, 1_000_000);
}

#[test]
fn the_list_names_each_controller_once() {
    // This computer's ports, whatever they are, and any OTG_SIM_STAND asks
    // for: listing moves nothing and opens nothing.
    let found = list().unwrap();
    for (i, c) in found.iter().enumerate() {
        assert!(!found[..i].iter().any(|o| o.key == c.key), "{c:?}");
    }
}

#[test]
fn a_simulated_controller_opens_only_while_listed() {
    let sim = |n| ControllerInfo {
        port: format!("sim:{n}"),
        key: ControllerKey::Sim(n),
        product: None,
        usb_ids: None,
    };
    // OTG_SIM_STAND=1 lists one: the second doesn't open.
    assert!(open_with(&sim(1), 1, false).is_ok());
    assert!(matches!(
        open_with(&sim(2), 1, false),
        Err(PortError::NoSim(2))
    ));
    assert!(open_with(&sim(2), 2, false).is_ok());
    assert!(matches!(
        open_with(&sim(1), 0, false),
        Err(PortError::NoSim(1))
    ));
}

/// `OTG_SIM_STAND_PACED` does nothing to a real stand (#3510): over a
/// serial port, a servo's reply sent at once is read as it came, and the
/// same bytes go out, with it set or not. On Linux only: a macOS
/// pseudo-terminal refuses the bus's speed.
#[cfg(target_os = "linux")]
#[test]
fn pacing_leaves_a_real_controller_alone() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let asked = |paced| {
        let (mut servo, computer) = TTYPort::pair().unwrap();
        servo.set_timeout(REPLY_TIMEOUT).unwrap();
        let port = ControllerInfo {
            port: computer.name().unwrap(),
            key: ControllerKey::Serial("5A7B012345".to_string()),
            product: None,
            usb_ids: None,
        };
        drop(computer);
        // Even with a simulated controller listed too.
        let mut stream = open_with(&port, 1, paced).unwrap();
        stream.write_all(&[0xFF, 0xFF, 1, 2, 1, 0xFB]).unwrap();
        let mut sent = [0; 6];
        servo.read_exact(&mut sent).unwrap();
        servo.write_all(&[0xFF, 0xFF, 1, 2, 0, 0xFC]).unwrap();
        let mut reply = [0; 6];
        stream.read_exact(&mut reply).unwrap();
        (sent, reply)
    };
    let as_it_came = ([0xFF, 0xFF, 1, 2, 1, 0xFB], [0xFF, 0xFF, 1, 2, 0, 0xFC]);
    assert_eq!(asked(true), as_it_came);
    assert_eq!(asked(false), as_it_came);
}

/// On every system, a real stand is opened at its own port, never as a
/// paced simulated one: with no such port it doesn't open, paced or not.
#[test]
fn a_real_controller_is_never_a_paced_one() {
    let port = ControllerInfo {
        port: "/no-such-port".to_string(),
        key: ControllerKey::Serial("5A7B012345".to_string()),
        product: None,
        usb_ids: None,
    };
    for paced in [true, false] {
        let opened = open_with(&port, 1, paced);
        assert!(matches!(opened, Err(PortError::Open { .. })), "{paced}");
    }
}

#[test]
fn no_usb_is_off_unless_set_to_something() {
    assert!(!usb_left_out(None));
    assert!(!usb_left_out(Some("")));
    assert!(!usb_left_out(Some("  ")));
    assert!(usb_left_out(Some("1")));
}

/// A tty's USB port path from sysfs (#3220): through the usb-serial port
/// (`ttyUSB0` under its interface) or straight to the interface
/// (`ttyACM0`); none for a tty not on USB or not there.
#[cfg(unix)]
#[test]
fn a_tty_is_known_by_its_usb_port_path() {
    use std::os::unix::fs::symlink;
    let sys = std::env::temp_dir().join(format!("otg-sysfs-tty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&sys);
    let usb = sys.join("devices/pci0000:00/0000:00:14.0/usb1");
    for (tty, dev) in [
        ("ttyUSB0", usb.join("1-2.3/1-2.3:1.0/ttyUSB0")),
        ("ttyACM0", usb.join("1-4/1-4:1.0")),
        ("ttyS0", sys.join("devices/platform/serial8250")),
    ] {
        std::fs::create_dir_all(&dev).unwrap();
        let class = sys.join("class/tty").join(tty);
        std::fs::create_dir_all(&class).unwrap();
        symlink(&dev, class.join("device")).unwrap();
    }
    assert_eq!(usb_port_in(&sys, "/dev/ttyUSB0").as_deref(), Some("1-2.3"));
    assert_eq!(usb_port_in(&sys, "/dev/ttyACM0").as_deref(), Some("1-4"));
    assert_eq!(usb_port_in(&sys, "/dev/ttyS0"), None);
    assert_eq!(usb_port_in(&sys, "/dev/ttyUSB9"), None);
    let _ = std::fs::remove_dir_all(&sys);
}
