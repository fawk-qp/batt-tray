use crate::device::{format_json, format_text};
use crate::vendor_hid::attach_and_write_stdout;
use crate::win32::{
    CoInitializeEx, CoUninitialize, SetDefaultDllDirectories, COINIT_MULTITHREADED,
    LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use crate::scanner;
use std::ptr::null_mut;
use std::time::Duration;

pub const DEFAULT_WATCH_INTERVAL_SECONDS: u64 = 5;
pub const MAX_WATCH_INTERVAL_SECONDS: u64 = 3600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliOptions {
    pub json: bool,
    pub watch: bool,
    pub interval_seconds: u64,
    pub device: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliAction {
    Tray,
    DumpHid,
    Snapshots(CliOptions),
}

pub fn parse_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args.into_iter().map(|arg| arg.as_ref().to_string()).collect();
    if args.is_empty() {
        return Ok(CliAction::Tray);
    }
    if args.len() == 1 && args[0] == "--dump-hid" {
        return Ok(CliAction::DumpHid);
    }
    if args.iter().any(|arg| arg == "--dump-hid") {
        return Err("--dump-hid cannot be combined with other arguments.".to_string());
    }

    let mut options = CliOptions {
        json: false,
        watch: false,
        interval_seconds: DEFAULT_WATCH_INTERVAL_SECONDS,
        device: None,
    };
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--json" => {
                if options.json {
                    return Err("--json was specified more than once.".to_string());
                }
                options.json = true;
            }
            "--watch" => {
                if options.watch {
                    return Err("--watch was specified more than once.".to_string());
                }
                options.watch = true;
                if index + 1 < args.len() && !args[index + 1].starts_with("--") {
                    index += 1;
                    options.interval_seconds = parse_watch_interval(&args[index])?;
                }
            }
            "--device" => {
                if options.device.is_some() {
                    return Err("--device was specified more than once.".to_string());
                }
                index += 1;
                let Some(filter) = args.get(index) else {
                    return Err("--device requires a nonempty filter.".to_string());
                };
                let filter = filter.trim();
                if filter.is_empty() || filter.starts_with("--") {
                    return Err("--device requires a nonempty filter.".to_string());
                }
                options.device = Some(filter.to_string());
            }
            unknown => return Err(format!("Unknown argument: {unknown}")),
        }
        index += 1;
    }

    if options.device.is_some() && !options.json && !options.watch {
        return Err("--device requires --json or --watch.".to_string());
    }
    if !options.json && !options.watch {
        return Err("Expected --json, --watch, or --dump-hid.".to_string());
    }
    Ok(CliAction::Snapshots(options))
}

fn parse_watch_interval(raw: &str) -> Result<u64, String> {
    if raw.is_empty() || !raw.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(format!(
            "Watch interval must be an integer from 1 to {MAX_WATCH_INTERVAL_SECONDS} seconds."
        ));
    }
    let seconds = raw.parse::<u64>().map_err(|_| {
        format!("Watch interval must be an integer from 1 to {MAX_WATCH_INTERVAL_SECONDS} seconds.")
    })?;
    if !(1..=MAX_WATCH_INTERVAL_SECONDS).contains(&seconds) {
        return Err(format!(
            "Watch interval must be an integer from 1 to {MAX_WATCH_INTERVAL_SECONDS} seconds."
        ));
    }
    Ok(seconds)
}

pub fn run_snapshots(options: &CliOptions) -> i32 {
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        let com_hr = CoInitializeEx(null_mut(), COINIT_MULTITHREADED);
        if com_hr < 0 {
            attach_and_write_stdout(&format!("Failed to initialize COM: 0x{com_hr:08X}\n"));
            return 1;
        }

        loop {
            let states = scanner::scan_all_devices();
            let mut output = if options.json {
                format_json(&states, options.device.as_deref())
            } else {
                format_text(&states, options.device.as_deref())
            };
            output.push('\n');
            attach_and_write_stdout(&output);
            if !options.watch {
                break;
            }
            std::thread::sleep(Duration::from_secs(options.interval_seconds));
        }

        CoUninitialize();
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<CliAction, String> {
        parse_args(args.iter().copied())
    }

    #[test]
    fn tray_and_dump_modes_remain_distinct() {
        assert_eq!(parse(&[]), Ok(CliAction::Tray));
        assert_eq!(parse(&["--dump-hid"]), Ok(CliAction::DumpHid));
    }

    #[test]
    fn json_single_snapshot_and_watch_defaults_are_parsed() {
        let action = parse(&["--json"]);
        assert_eq!(
            action,
            Ok(CliAction::Snapshots(CliOptions {
                json: true,
                watch: false,
                interval_seconds: 5,
                device: None,
            }))
        );

        let action = parse(&["--watch", "--json", "--device", "  MoUsE  "]);
        assert_eq!(
            action,
            Ok(CliAction::Snapshots(CliOptions {
                json: true,
                watch: true,
                interval_seconds: 5,
                device: Some("MoUsE".to_string()),
            }))
        );
    }

    #[test]
    fn watch_accepts_bounded_optional_intervals() {
        for value in ["1", "60", "3600"] {
            let action = parse(&["--watch", value]).unwrap();
            let CliAction::Snapshots(options) = action else {
                panic!("expected snapshot mode");
            };
            assert!(options.watch);
            assert!(!options.json);
            assert_eq!(options.interval_seconds, value.parse::<u64>().unwrap());
        }
    }

    #[test]
    fn invalid_arguments_fail_before_tray_startup() {
        let cases: &[&[&str]] = &[
            &["--watch", "0"],
            &["--watch", "3601"],
            &["--watch", "-1"],
            &["--watch", "1.5"],
            &["--watch", "abc"],
            &["--watch", ""],
            &["--device"],
            &["--device", ""],
            &["--device", "mouse"],
            &["--json", "--json"],
            &["--watch", "--watch"],
            &["--json", "--dump-hid"],
            &["--interval", "2"],
            &["positional"],
            &["--unknown"],
        ];

        for args in cases {
            assert!(parse(args).is_err(), "arguments should fail: {args:?}");
        }
    }
}
