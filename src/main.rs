use std::fs::File;
use std::process::ExitCode;

use clap::{App, Arg};
use stlwrap::{wrap_stl_reader_writer, Axis, WrapConfig};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let matches = App::new("stlwrap")
        .version("0.2.0")
        .author("James Stanley <james@incoherency.co.uk>")
        .about("Wrap an STL file into a cylinder")
        .usage("stlwrap [OPTIONS] <FILE>")
        .arg(Arg::with_name("FILE")
                 .index(1)
                 .required(true)
                 .help("A cool file"))
        .arg(Arg::with_name("max-length")
                 .short("m")
                 .long("max-length")
                 .value_name("LENGTH")
                 .takes_value(true)
                 .default_value("1")
                 .help("Maximum allowed triangle side length before wrapping"))
        .arg(Arg::with_name("angle-axis")
                 .short("a")
                 .long("angle-axis")
                 .takes_value(true)
                 .possible_values(&["x", "y", "z"])
                 .default_value("x")
                 .help("Axis to map to polar angle around the cylinder"))
        .arg(Arg::with_name("radius-axis")
                 .short("r")
                 .long("radius-axis")
                 .takes_value(true)
                 .possible_values(&["x", "y", "z"])
                 .default_value("y")
                 .help("Axis to map to radial distance from cylinder axis"))
        .get_matches();

    let stlfilename = matches
        .value_of("FILE")
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing FILE argument"))?;

    let max_length = matches
        .value_of("max-length")
        .expect("clap provides default for max-length")
        .parse::<f32>()?;
    let angle_axis = Axis::parse(matches.value_of("angle-axis").unwrap_or("x"))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid angle-axis"))?;
    let radius_axis = Axis::parse(matches.value_of("radius-axis").unwrap_or("y"))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid radius-axis"))?;

    let mut file = File::open(stlfilename)?;
    let mut out = File::create(stlfilename.to_owned() + ".wrap")?;

    wrap_stl_reader_writer(
        &mut file,
        &mut out,
        WrapConfig {
            max_length,
            angle_axis,
            radius_axis,
        },
    )?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
