//! The native messaging host of the browser extension.
//!
//! The browser starts this program when the extension opens a connection.
//! It speaks the native messaging protocol on its standard input and output
//! and forwards everything to the running app over a loopback socket, so
//! the app can ask the browser for its open tabs.
//!
//! The program is a plain proxy. It never looks at a tab and never writes
//! one down.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;

use flickdash_browser_bridge::descriptor::{default_descriptor_path, read_descriptor, Descriptor};
use flickdash_browser_bridge::framing::{read_frame, write_frame};
use flickdash_browser_bridge::protocol::BridgeMessage;

/// The environment variable that overrides where the descriptor is looked up.
const DESCRIPTOR_ENV: &str = "FLICKDASH_BRIDGE_FILE";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // The browser reads the standard error of the host, so a short
            // line is enough. Nothing about the user is written here.
            eprintln!("flickdash-host: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Connects to the app and proxies the session until one side closes.
fn run() -> Result<(), String> {
    let descriptor = load_descriptor()?;
    let stream = connect(&descriptor)?;
    let mut writer = stream.try_clone().map_err(|error| error.to_string())?;
    let reader = stream;
    authenticate(&mut writer, &descriptor)?;
    let to_app = thread::spawn(move || pump(reader, &mut writer));
    let to_browser = pump(io::stdin(), &mut io::stdout());
    // The session ends when either side closes. The browser restarts the
    // host on the next connection, so the first finished side ends the
    // program.
    let _ = to_app.join();
    to_browser?;
    Ok(())
}

/// Reads frames from one side and writes them to the other.
fn pump<R: Read, W: Write>(mut source: R, mut target: W) -> Result<(), String> {
    loop {
        let frame = read_frame(&mut source).map_err(|error| error.to_string())?;
        let Some(payload) = frame else {
            return Ok(());
        };
        if write_frame(&mut target, &payload).is_err() {
            return Ok(());
        }
    }
}

/// Reads the descriptor of the running app.
fn load_descriptor() -> Result<Descriptor, String> {
    read_descriptor(&descriptor_path())
}

/// Where the descriptor is looked up.
fn descriptor_path() -> PathBuf {
    if let Some(path) = std::env::var_os(DESCRIPTOR_ENV) {
        return PathBuf::from(path);
    }
    default_descriptor_path().unwrap_or_else(|| PathBuf::from(DESCRIPTOR_ENV))
}

/// Opens the connection to the app.
fn connect(descriptor: &Descriptor) -> Result<TcpStream, String> {
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, descriptor.port);
    TcpStream::connect(address).map_err(|error| error.to_string())
}

/// Proves to the app that this host may talk to it.
fn authenticate(writer: &mut TcpStream, descriptor: &Descriptor) -> Result<(), String> {
    let message = BridgeMessage::Auth {
        token: descriptor.token.clone(),
    };
    let payload = serde_json::to_vec(&message).map_err(|error| error.to_string())?;
    write_frame(writer, &payload).map_err(|error| error.to_string())
}
