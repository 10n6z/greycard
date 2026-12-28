//! Try the tethering layer on a real camera, and print what it says.
//!
//!     cargo run -p greycard-tether --example tether_probe -- --help
//!
//! With no flags it lists the cameras on the bus and opens none. It has
//! no way to delete from a card or format one, changes a camera setting
//! only under the flags that say so, and writes only new files, only in
//! the empty folder it is given.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use greycard_tether::canon::events::{Event, Object};
use greycard_tether::canon::exposure::Scale;
use greycard_tether::canon::format::Raw;
use greycard_tether::canon::{self, Destination, Eos, Focus, property};
use greycard_tether::fuji::{self, Fujifilm};
use greycard_tether::session::Session;
use greycard_tether::transport::Transport;
use greycard_tether::{Error, usb};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// A frame larger than this is taken for a mistake.
const LARGEST: u64 = 1 << 30;

#[derive(Parser)]
#[command(about = "Try the tethering layer on a camera")]
struct Args {
    /// Which camera, by its number in the list
    #[arg(long, default_value_t = 1)]
    device: usize,
    /// Open the camera and print what it can do
    #[arg(long)]
    info: bool,
    /// Open a Canon remote session and print its events
    #[arg(long)]
    canon: bool,
    /// How long to listen for events
    #[arg(long, default_value_t = 20, value_name = "SECONDS", requires = "canon")]
    seconds: u64,
    /// Shoot one frame
    #[arg(long, requires = "canon")]
    capture: bool,
    /// Shoot without focusing
    #[arg(long, requires = "capture")]
    no_focus: bool,
    /// Save new frames in this folder, which must exist and be empty
    #[arg(long, value_name = "FOLDER", requires = "canon")]
    download: Option<PathBuf>,
    /// CHANGES A SETTING: where frames go. Put back at the end
    #[arg(long, value_enum, requires = "download")]
    destination: Option<Place>,
    /// CHANGES A SETTING: the ISO, such as 400 or auto
    #[arg(long, requires = "canon")]
    iso: Option<String>,
    /// CHANGES A SETTING: the aperture, such as 5.6
    #[arg(long, requires = "canon")]
    aperture: Option<String>,
    /// CHANGES A SETTING: the shutter speed, such as 1/125
    #[arg(long, requires = "canon")]
    shutter: Option<String>,
    /// CHANGES A SETTING: record this raw and nothing beside it
    #[arg(long, value_enum, requires = "canon")]
    format: Option<Format>,
    /// Read a Fujifilm's tether state. Changes nothing
    #[arg(long, conflicts_with = "canon")]
    fuji: bool,
    /// Print each operation and record as it passes
    #[arg(long)]
    trace: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Place {
    Card,
    Host,
    Both,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Raw,
    Craw,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Stopped: {e}.");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Outcome<()> {
    let args = Args::parse();
    let level = if args.trace { "trace" } else { "warn" };
    tracing_subscriber::fmt()
        .with_env_filter(format!("warn,greycard_tether={level}"))
        .with_writer(io::stderr)
        .init();

    if let Some(folder) = &args.download
        && fs::read_dir(folder)
            .map_err(|e| format!("{}: {e}", folder.display()))?
            .next()
            .is_some()
    {
        return Err(format!("{} is not empty", folder.display()).into());
    }

    let devices = usb::devices()?;
    if devices.is_empty() {
        println!("No still-image device on the bus.");
        return Ok(());
    }
    for (i, d) in devices.iter().enumerate() {
        let (vendor, product) = (d.vendor_id(), d.product_id());
        let known = match vendor {
            usb::CANON => canon::known_body(product),
            usb::FUJIFILM => fuji::known_body(product),
            _ => None,
        };
        println!(
            "{}. {vendor:04x}:{product:04x} at {}: {} {} ({})",
            i + 1,
            d.place(),
            d.maker().escape_debug(),
            d.name().escape_debug(),
            known.unwrap_or("no facts for this id"),
        );
    }
    if !(args.info || args.canon || args.fuji) {
        return Ok(());
    }

    let device = args
        .device
        .checked_sub(1)
        .and_then(|i| devices.get(i))
        .ok_or("there is no camera with that number")?;
    let transport = device.open().map_err(|e| match e {
        Error::Busy => "another program is using the camera; see the run sheet on gvfs".into(),
        e => Box::<dyn std::error::Error>::from(e),
    })?;
    let session = Session::open(transport)?;
    if args.info {
        print_info(&session);
    }
    let session = if args.canon {
        canon_session(session, &args)?
    } else if args.fuji {
        fuji_state(session)?
    } else {
        session
    };
    session.close()?;
    println!("Session closed.");
    Ok(())
}

fn print_info<T: Transport>(session: &Session<T>) {
    let info = session.info();
    println!("Maker: {}", info.manufacturer.escape_debug());
    println!("Model: {}", info.model.escape_debug());
    println!("Firmware: {}", info.version.escape_debug());
    // The number itself is the owner's; this output gets passed on.
    println!("Serial number: {} characters", info.serial.len());
    println!(
        "Vendor extension: {:#x}, version {}, {:?}",
        info.vendor_extension, info.vendor_extension_version, info.vendor_extension_desc
    );
    for (name, codes) in [
        ("Operations", &info.operations),
        ("Events", &info.events),
        ("Properties", &info.properties),
        ("Capture formats", &info.capture_formats),
        ("Image formats", &info.image_formats),
    ] {
        let codes: Vec<String> = codes.iter().map(|c| format!("{c:04x}")).collect();
        println!("{name}: {}", codes.join(" "));
    }
}

/// The Canon part. Remote mode is left whatever goes wrong in it.
fn canon_session<T: Transport>(session: Session<T>, args: &Args) -> Outcome<Session<T>> {
    let mut eos = Eos::start(session)?;
    let done = canon_trial(&mut eos, args);
    let session = eos.finish()?;
    if let Err(e) = done {
        session.close()?;
        return Err(e);
    }
    Ok(session)
}

fn canon_trial<T: Transport>(eos: &mut Eos<T>, args: &Args) -> Outcome<()> {
    println!("Remote session open.");
    print_state(eos);

    for (scale, code, wanted) in [
        (Scale::Iso, property::ISO, &args.iso),
        (Scale::Aperture, property::APERTURE, &args.aperture),
        (Scale::Shutter, property::SHUTTER_SPEED, &args.shutter),
    ] {
        if let Some(name) = wanted {
            let value = scale
                .value(name)
                .ok_or_else(|| format!("{name} is not on Canon's {scale:?} scale"))?;
            eos.set_number(code, value)?;
            println!("Set {scale:?} to {name}.");
        }
    }
    if let Some(format) = args.format {
        eos.set_raw(match format {
            Format::Raw => Raw::Plain,
            Format::Craw => Raw::Compact,
        })?;
        println!("Set the image format.");
    }
    if let Some(place) = args.destination {
        eos.set_destination(match place {
            Place::Card => Destination::Card,
            Place::Host => Destination::Host,
            Place::Both => Destination::Both,
        })?;
        println!("Set the destination.");
    }

    // What the start and the settings brought is not news.
    let old = eos.poll()?;
    println!("{} records at the start.", old.len());

    let began = Instant::now();
    if args.capture {
        let focus = if args.no_focus {
            Focus::Leave
        } else {
            Focus::Auto
        };
        eos.shoot(focus)?;
        println!("{:7.3} s  released", began.elapsed().as_secs_f32());
    }
    println!("Listening for {} s.", args.seconds);
    while began.elapsed() < Duration::from_secs(args.seconds) {
        for event in eos.poll()? {
            println!(
                "{:7.3} s  {}",
                began.elapsed().as_secs_f32(),
                describe(&event)
            );
            let (Event::Added(object) | Event::Transfer(object)) = &event else {
                continue;
            };
            let Some(folder) = args.download.as_deref() else {
                continue;
            };
            if !canon::is_frame(object) {
                continue;
            }
            match save(eos, object, folder) {
                Ok(told) => println!("           {told}"),
                Err(e) => println!("           not saved: {e}"),
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

fn print_state<T: Transport>(eos: &Eos<T>) {
    for (scale, code) in [
        (Scale::Iso, property::ISO),
        (Scale::Aperture, property::APERTURE),
        (Scale::Shutter, property::SHUTTER_SPEED),
    ] {
        let now = eos.number(code).map(|v| named(scale, v));
        let options: Vec<String> = eos
            .options(code)
            .map(|o| o.values().iter().map(|&v| named(scale, v)).collect())
            .unwrap_or_default();
        println!(
            "{scale:?}: {} of [{}]{}",
            now.as_deref().unwrap_or("not told"),
            options.join(", "),
            if eos.picks(code) {
                ", the camera picks it in this mode"
            } else {
                ""
            }
        );
    }
    println!("Exposure mode: {:?}", eos.number(property::EXPOSURE_MODE));
    println!(
        "Destination: {:?} ({:x?}) of {:x?}",
        eos.destination(),
        eos.number(property::DESTINATION),
        eos.options(property::DESTINATION).map(|o| o.values()),
    );
    println!("Shots left: {:?}", eos.number(property::AVAILABLE_SHOTS));
    for (name, code) in [
        ("Image format", property::IMAGE_FORMAT),
        ("Image format, card 1", property::IMAGE_FORMAT_CARD_1),
        ("Image format, card 2", property::IMAGE_FORMAT_CARD_2),
        ("Image format, computer", property::IMAGE_FORMAT_HOST),
    ] {
        let now = eos.image_format(code).map(|f| f.to_string());
        let count = eos.options(code).map_or(0, |o| o.formats().len());
        println!(
            "{name}: {} of {count} choices",
            now.as_deref().unwrap_or("not told")
        );
    }
}

fn named(scale: Scale, value: u32) -> String {
    match scale.name(value) {
        Some(name) => name.into(),
        None => format!("{value:#x}"),
    }
}

/// An event in words. A property's value is shown only for those we
/// know: the owner's name is among the rest.
fn describe(event: &Event) -> String {
    match event {
        Event::Property { property, value } => {
            let number = value
                .first_chunk()
                .map_or(0, |bytes| u32::from_le_bytes(*bytes));
            match *property {
                property::ISO => format!("ISO {}", named(Scale::Iso, number)),
                property::APERTURE => format!("aperture {}", named(Scale::Aperture, number)),
                property::SHUTTER_SPEED => format!("shutter {}", named(Scale::Shutter, number)),
                property::DESTINATION | property::AVAILABLE_SHOTS => {
                    format!("property {property:04x} = {number:#x}")
                }
                _ => format!("property {property:04x}, {} bytes", value.len()),
            }
        }
        Event::Options { property, .. } => format!("choices for property {property:04x}"),
        Event::Added(o) => format!("ADDED {}", describe_object(o)),
        Event::Copy(o) => format!("the other card's copy, {}", describe_object(o)),
        Event::Transfer(o) => format!("TRANSFER {}", describe_object(o)),
        Event::Changed(o) => format!("changed {}", describe_object(o)),
        Event::Removed(handle) => format!("removed {handle:08x}"),
        Event::Status(status) => format!("camera status {status}"),
        Event::WillShutDown => "the camera will shut down soon".into(),
        Event::Other { code, body } => format!("record {code:04x}, {} bytes", body.len()),
    }
}

fn describe_object(o: &Object) -> String {
    format!(
        "{:08x}, card {:x?}, format {:04x}, {} bytes, name {:?}",
        o.handle, o.storage, o.format, o.size, o.name
    )
}

/// Fetch a frame into a new file in `folder`. The camera is told a
/// frame from its memory is safe only once the file is on the disk.
fn save<T: Transport>(eos: &mut Eos<T>, object: &Object, folder: &Path) -> Outcome<String> {
    let name = eos.name(object)?.unwrap_or_default();
    let create = |path: PathBuf| {
        let made = OpenOptions::new().write(true).create_new(true).open(&path);
        made.map(|file| (path, file))
    };
    // Two frames can share a name: a raw on one card and a C-RAW on the
    // other. The second takes its handle.
    let (path, mut file) = match create(folder.join(file_name(object, &name))) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            create(folder.join(file_name(object, "")))?
        }
        made => made?,
    };
    let began = Instant::now();
    let written = write_frame(eos, object, &mut file);
    if let Err(e) = written {
        // The file is ours, made above, and not whole.
        drop(file);
        fs::remove_file(&path)?;
        return Err(e.into());
    }
    let took = began.elapsed().as_secs_f32();
    let size = file.metadata()?.len();
    eos.acknowledge(object)?;
    let rate = size as f32 / 1e6 / took;
    Ok(format!(
        "saved {}, {size} bytes in {took:.2} s ({rate:.0} MB/s)",
        path.display()
    ))
}

fn write_frame<T: Transport>(
    eos: &mut Eos<T>,
    object: &Object,
    file: &mut File,
) -> Result<(), Error> {
    eos.fetch(object, LARGEST, file)?;
    file.flush().map_err(Error::Write)?;
    file.sync_all().map_err(Error::Write)
}

/// The camera's own name for the frame when it is a plain one, or one
/// made from its handle: a camera does not choose where we write.
fn file_name(object: &Object, name: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let ok = |s: &str| (1..=32).contains(&s.len()) && s.chars().all(plain);
    match name.split_once('.') {
        Some((stem, extension)) if ok(stem) && ok(extension) => name.into(),
        _ => {
            let extension = match object.format {
                canon::object_format::CR3 => "cr3",
                canon::object_format::CR2 => "cr2",
                0x3801 => "jpg",
                _ => "bin",
            };
            format!("frame-{:08x}.{extension}", object.handle)
        }
    }
}

fn fuji_state<T: Transport>(session: Session<T>) -> Outcome<Session<T>> {
    let mut camera = Fujifilm::start(session)?;
    for (name, code) in [
        ("Priority", fuji::property::PRIORITY),
        ("Release", fuji::property::RELEASE),
        ("Focus", fuji::property::FOCUS),
    ] {
        match camera.get(code) {
            Ok(value) => println!("{name} ({code:04x}): {value:#06x}"),
            Err(e) => println!("{name} ({code:04x}): {e}"),
        }
    }
    match camera.changes() {
        Ok(changes) => {
            for c in changes {
                println!("Changed: {:04x} = {:#x}", c.property, c.value);
            }
        }
        Err(e) => println!("Changes: {e}"),
    }
    Ok(camera.finish()?)
}
