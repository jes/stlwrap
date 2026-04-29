use std::fs::File;
use std::process::ExitCode;

use clap::{App, Arg};
use stlwrap::{wrap_stl_reader_writer, Axis, WrapConfig};

fn default_output_filename(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let base = if lower.ends_with(".stl") {
        &input[..input.len() - 4]
    } else {
        input
    };
    format!("{base}.wrap.stl")
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let matches = App::new("stlwrap")
        .version("0.2.1")
        .author("James Stanley <james@incoherency.co.uk>")
        .about("Wrap an STL file into a cylinder")
        .usage("stlwrap [OPTIONS] <FILE>")
        .arg(Arg::with_name("FILE")
                 .index(1)
                 .required(true)
                 .help("An STL file to wrap"))
        .arg(Arg::with_name("max-length")
                 .short("m")
                 .long("max-length")
                 .value_name("LENGTH")
                 .takes_value(true)
                 .default_value("1")
                 .help("Maximum allowed triangle side length before wrapping (in model units, e.g. mm)"))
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
        .arg(Arg::with_name("output")
                 .short("o")
                 .long("output")
                 .value_name("FILE")
                 .takes_value(true)
                 .help("Output STL filename (default is e.g. \"input.stl\" -> \"input.wrap.stl\")"))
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
    let output_filename = matches
        .value_of("output")
        .map(str::to_owned)
        .unwrap_or_else(|| default_output_filename(stlfilename));

    let mut file = File::open(stlfilename)?;
    let mut out = File::create(output_filename)?;

    wrap_stl_reader_writer(
        &mut file,
        &mut out,
        WrapConfig {
            max_length,
            angle_axis,
            radius_axis,
            origin_offset: [0.0, 0.0, 0.0],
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
