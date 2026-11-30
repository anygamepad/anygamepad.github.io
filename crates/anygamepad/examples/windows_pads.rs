//! Lists the gamepads the Windows providers see and prints their canonical
//! state while buttons change (C5). East moves a pad's lights to the next
//! player and colour, if it has them; west rumbles while held.
//!
//! ```sh
//! # XInput pads (Xbox and pads in XInput mode), and the other HID pads
//! # (PlayStation and Switch Pro through their protocol drivers, the rest
//! # through Windows' HID parser):
//! cargo run -p anygamepad --example windows_pads
//! # One of them only:
//! cargo run -p anygamepad --example windows_pads -- --hid
//! cargo run -p anygamepad --example windows_pads -- --xinput
//! ```
//!
//! Generic HID pads get their mapping from the embedded database; without
//! one, only their raw values change.

#[cfg(target_os = "windows")]
fn main() {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use anygamepad::db::Database;
    use anygamepad::mapping::Mapper;
    use anygamepad::model::raw::RawState;
    use anygamepad::model::{Button, GamepadState, OutputCommand, Rgb, Rumble};
    use anygamepad::native::windows::{HidProvider, XInputProvider};
    use anygamepad::provider::{Access, Provider, ProviderEvent};

    const COLOURS: [Rgb; 4] = [
        Rgb { r: 0, g: 0, b: 255 },
        Rgb { r: 255, g: 0, b: 0 },
        Rgb { r: 0, g: 255, b: 0 },
        Rgb {
            r: 255,
            g: 0,
            b: 255,
        },
    ];

    let database = Database::embedded();
    let hid_only = std::env::args().any(|arg| arg == "--hid");
    let xinput_only = std::env::args().any(|arg| arg == "--xinput");
    let mut providers: Vec<(&str, Box<dyn Provider>)> = Vec::new();
    if !xinput_only {
        match HidProvider::new() {
            Ok(provider) => providers.push(("hid", Box::new(provider))),
            Err(error) => eprintln!("HID: {error}"),
        }
    }
    if !hid_only {
        providers.push(("xinput", Box::new(XInputProvider::new())));
    }

    let mut player = 0u8;
    let mut pads = BTreeMap::new();
    let mut events = Vec::new();
    println!("Waiting for gamepads (Ctrl+C to quit)...");
    loop {
        std::thread::sleep(Duration::from_millis(8));
        for (index, (name, provider)) in providers.iter_mut().enumerate() {
            events.clear();
            if let Err(error) = provider.update(&mut events) {
                eprintln!("{name} update: {error}");
            }
            for event in &events {
                match *event {
                    ProviderEvent::Added(id) => {
                        let info = provider.info(id).expect("added device").clone();
                        let identity = &info.identity;
                        let mapper = match Mapper::from_database(&database, identity, &info.layout)
                        {
                            Some((mapper, profile)) => {
                                println!("  profile: {}", profile.name);
                                mapper
                            }
                            None => Mapper::new(&Default::default(), &info.layout),
                        };
                        println!(
                            "+ {name} {id:?} {} ({:04x}:{:04x}, {}): {} buttons, {} axes, {} hats, sensors {:?}, touchpads {}, battery {}, outputs {:?}",
                            identity.product_name.as_deref().unwrap_or("?"),
                            identity.vendor_id.unwrap_or(0),
                            identity.product_id.unwrap_or(0),
                            identity.transport,
                            info.layout.buttons.len(),
                            info.layout.axes.len(),
                            info.layout.hats.len(),
                            info.layout.sensors,
                            info.layout.touchpads.len(),
                            info.layout.battery,
                            info.outputs,
                        );
                        match provider.open(id, Access::Shared) {
                            Ok(()) => {
                                let raw = RawState::for_layout(&info.layout);
                                pads.insert((index, id), (mapper, raw, GamepadState::new()));
                            }
                            Err(error) => eprintln!("  open: {error}"),
                        }
                    }
                    ProviderEvent::Removed(id) => {
                        println!("- {name} {id:?}");
                        pads.remove(&(index, id));
                    }
                }
            }
            if provider.inaccessible() > 0 {
                eprintln!(
                    "{name}: {} gamepad(s) Windows refused to open",
                    provider.inaccessible()
                );
            }
        }

        for (&(index, id), (mapper, raw, last)) in &mut pads {
            let (name, provider) = &mut providers[index];
            if let Err(error) = provider.poll(id, raw) {
                eprintln!("{name} {id:?} poll: {error}");
                continue;
            }
            let mut state = GamepadState::new();
            mapper.apply(raw, &mut state);
            if state.buttons != last.buttons {
                let pressed: Vec<_> = state.buttons.iter().map(|b| b.as_str()).collect();
                println!(
                    "{name} {id:?} {pressed:?} left ({:.2}, {:.2}) right ({:.2}, {:.2}) triggers {:.2} {:.2} power {:?}",
                    state.left_stick().x,
                    state.left_stick().y,
                    state.right_stick().x,
                    state.right_stick().y,
                    state.axis(anygamepad::model::Axis::LeftTrigger),
                    state.axis(anygamepad::model::Axis::RightTrigger),
                    raw.power,
                );
                if state.pressed(Button::East) && !last.pressed(Button::East) {
                    player = player % 4 + 1;
                    let colour = COLOURS[usize::from(player) - 1];
                    let _ = provider.send(id, OutputCommand::PlayerNumber(player));
                    let _ = provider.send(id, OutputCommand::Lightbar(colour));
                }
                if state.pressed(Button::West) != last.pressed(Button::West) {
                    let strength = if state.pressed(Button::West) {
                        0.5
                    } else {
                        0.0
                    };
                    let rumble = Rumble {
                        low_frequency: strength,
                        high_frequency: strength,
                    };
                    if let Err(error) = provider.send(id, OutputCommand::Rumble(rumble)) {
                        eprintln!("{name} {id:?} rumble: {error}");
                    }
                }
            }
            if let Some(sample) = raw.motion.last() {
                if state.buttons.contains(Button::South) {
                    println!("{name} {id:?} motion {sample:?}");
                }
            }
            *last = state;
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This example needs Windows.");
}
