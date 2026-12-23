use lumo::{Hub, State};
use std::net::Ipv4Addr;
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mut state = State::new(args.next().unwrap().into());
    for path in args {
        state.add(path.into()).unwrap();
    }
    let hub = Hub::start(Ipv4Addr::LOCALHOST, state).unwrap();
    println!("{}", hub.ticket());
    for line in std::io::stdin().lines() {
        match line.unwrap().as_str() {
            "stop" => break,
            "rotate" => hub.disconnect(),
            _ => println!("{}", hub.ticket()),
        }
    }
}
