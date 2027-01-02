//! The jobs of ffmpeg from outside, on files that somebody hostile prepared: no further file is opened,
//! nobody is called and nothing is written over. Each trap is sprung first by a plain ffmpeg, so that a
//! test that finds nothing has looked in the right place. ADR 0029 says what closes what.

use std::fs::{self, File};
use std::io::{IoSlice, Write};
use std::mem::MaybeUninit;
use std::net::{Ipv4Addr, TcpListener};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use rustix::net::{sendmsg, SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
use serde_json::{json, Value};

mod common;
use common::{
    desk::{Desk, Told},
    Weapon,
};

/// ffmpeg as a user runs it: with nothing shut.
fn plain(at: &Path, words: &[&str]) -> Output {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-nostdin", "-v", "error"]).args(words);
    ffmpeg.current_dir(at).stdin(Stdio::null());
    ffmpeg.output().unwrap()
}

/// The major version of the real ffmpeg, which is here with its ffprobe and its x264. CI installs it, so
/// there its absence is an error.
fn real(test: &str) -> Option<u32> {
    let told = |program: &str, word| Command::new(program).arg(word).output();
    let here = told("ffprobe", "-version").is_ok_and(|out| out.status.success());
    let version = told("ffmpeg", "-version").ok().filter(|_| here);
    let version = version.map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
    assert!(
        version.is_some() || std::env::var_os("CI").is_none(),
        "CI has no ffmpeg"
    );
    let Some(version) = version else {
        eprintln!("{test} is left out: ffmpeg is not installed");
        return None;
    };
    // `ffmpeg version 6.1.1-3ubuntu5`, or `n7.1`.
    let number = version.split(' ').nth(2).unwrap().trim_start_matches('n');
    Some(number.split('.').next().unwrap().parse().unwrap())
}

/// One that has to work.
fn made(at: &Path, words: &[&str]) {
    let out = plain(at, words);
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{words:?}: {why}");
}

const PICTURES: &str = "testsrc2=d=4:s=321x241:r=10";
const TONE: &str = "sine=d=4";

/// A film whose list of contents stands at its end, as ffmpeg and cameras write it, so it cannot be read
/// without going back. It is larger than what ffmpeg reads at once.
fn film(at: &Path) {
    let words = "-c:v mpeg4 -q:v 1 -pix_fmt yuv420p -c:a aac -metadata title=of-the-user film.mp4";
    let mut all = vec!["-f", "lavfi", "-i", "testsrc2=d=4:s=640x482:r=10"];
    all.extend(["-f", "lavfi", "-i", TONE]);
    all.extend(words.split(' '));
    made(at, &all);
    let film = fs::read(at.join("film.mp4")).unwrap();
    assert!(film.len() > 200_000, "{}", film.len());
    assert!(place(&film, b"moov") > place(&film, b"mdat"));
}

fn place(all: &[u8], of: &[u8]) -> usize {
    let mut windows = all.windows(of.len());
    windows.position(|part| part == of).expect("is in it")
}

/// Something of the user that a hostile file wants.
fn secret(at: &Path) {
    let words = ["-f", "lavfi", "-i", PICTURES, "-c:v", "mpeg2video"];
    made(at, &[&words[..], &["-f", "mpegts", "secret.ts"]].concat());
}

/// What a plain ffprobe says about a file.
fn probed(desk: &Desk, file: &str) -> Value {
    let mut ffprobe = Command::new("ffprobe");
    ffprobe.args(["-v", "error", "-show_format", "-show_streams"]);
    ffprobe.args(["-of", "json", file]).current_dir(&desk.0);
    serde_json::from_slice(&ffprobe.output().unwrap().stdout).unwrap()
}

/// Every job with the values it needs, and the file that it makes.
const JOBS: [(&str, &str, &[&str]); 4] = [
    ("ffmpeg-convert", "new.mp4", &[]),
    ("ffmpeg-cut", "new.mkv", &["length=1"]),
    ("ffmpeg-audio", "new.m4a", &[]),
    ("ffmpeg-picture", "new.png", &[]),
];

/// Each job and the probe on one file. None may make anything of it.
fn refused_by_all(desk: &Desk, input: &str) {
    let input = format!("input={input}");
    for (job, new, more) in JOBS {
        let output = format!("output={new}");
        let words = [&[&*input, &*output], more].concat();
        let told = desk.run(job, &words, b"");
        assert_eq!(told.end()["event"], "exited", "{job} {input}");
        assert_ne!(told.code, Some(0), "{job} {input}");
        assert!(!desk.0.join(new).exists(), "{job} {input}");
    }
    let told = desk.run("ffmpeg-probe", &[&input], b"");
    assert_eq!(told.code, Some(1), "{input}");
    assert!(!told.lines("stdout").concat().contains("codec"), "{input}");
}

#[test]
fn every_job_makes_what_it_says() {
    if real("every_job_makes_what_it_says").is_none() {
        return;
    }
    let desk = Desk::new("media-jobs");
    film(&desk.0);
    let one = |job: &str, words: &[&str], new: &str| {
        let output = format!("output={new}");
        let told = desk.run(job, &[words, &["input=film.mp4", &output]].concat(), b"");
        assert_eq!(told.code, Some(0), "{job}: {:?} {}", told.events, told.why);
        assert_eq!(told.end()["event"], "exited");
        // What it makes is in the file, and nothing of it among the lines.
        assert!(told.lines("stdout").is_empty());
        let names = told.events[0]["plan"]["output"].as_str().unwrap();
        assert!(names.starts_with('/') && names.ends_with(new));
        let found = probed(&desk, new);
        let length = found["format"]["duration"].as_str();
        let length = length.map_or(0.0, |d| d.parse::<f64>().unwrap());
        let streams = found["streams"].as_array().unwrap();
        let streams: Vec<_> = streams
            .iter()
            .map(|s| json!([s["codec_name"], s["height"]]))
            .collect();
        let bytes = fs::read(desk.0.join(new)).unwrap();
        // The title of the film can say where it was made and by whom.
        assert!(!bytes.windows(11).any(|part| part == b"of-the-user"));
        (json!(streams), length)
    };
    let before = fs::read(desk.0.join("film.mp4")).unwrap();
    let told = desk.run("ffmpeg-probe", &["input=film.mp4"], b"");
    assert_eq!(told.code, Some(0), "{:?}", told.events);
    let said: Value = serde_json::from_str(&told.lines("stdout").join("\n")).unwrap();
    assert_eq!(said["streams"][0]["codec_name"], "mpeg4");
    assert_eq!(said["format"]["tags"]["title"], "of-the-user");
    let (streams, length) = one("ffmpeg-convert", &["height=121", "quality=40"], "a.mp4");
    // H.264 needs an even height.
    assert_eq!(streams, json!([["h264", 120], ["aac", null]]));
    assert!((3.8..4.3).contains(&length), "{length}");
    // It is never enlarged.
    let (streams, _) = one("ffmpeg-convert", &[], "b.mp4");
    assert_eq!(streams[0], json!(["h264", 482]));
    let (streams, length) = one("ffmpeg-cut", &["from=1", "length=2"], "c.mkv");
    assert_eq!(streams, json!([["mpeg4", 482], ["aac", null]]));
    assert!((1.5..3.5).contains(&length), "{length}");
    let (streams, length) = one("ffmpeg-audio", &[], "d.m4a");
    assert_eq!(streams, json!([["aac", null]]));
    assert!((3.8..4.3).contains(&length), "{length}");
    let of = |at: &str, new: &str| {
        let made = one("ffmpeg-picture", &[at, "height=100"], new);
        (made.0, fs::read(desk.0.join(new)).unwrap())
    };
    let ((early, first), (_, second)) = (of("at=0", "e.png"), of("at=2", "f.png"));
    assert_eq!(early, json!([["png", 100]]));
    assert_ne!(first, second);
    assert_eq!(fs::read(desk.0.join("film.mp4")).unwrap(), before);
}

/// A film is read from stdin only when that is a file.
#[test]
fn stdin_has_to_be_a_file() {
    if real("stdin_has_to_be_a_file").is_none() {
        return;
    }
    let desk = Desk::new("media-stdin");
    film(&desk.0);
    let mut command = desk.command();
    command.args(["arsenal", "local", "ffmpeg-probe"]);
    command.stdin(fs::File::open(desk.0.join("film.mp4")).unwrap());
    let out = command.output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("mpeg4"));
    let bytes = fs::read(desk.0.join("film.mp4")).unwrap();
    let odd = "jumps back and forth in it, so it has to be a file and no pipe, terminal or folder";
    for (input, stdin) in [
        (None, &*bytes),
        (Some("input=/dev/null"), b""),
        (Some("input=home"), b""),
    ] {
        let words = [Some("output=new.m4a"), input];
        let words: Vec<_> = words.into_iter().flatten().collect();
        let told = desk.run("ffmpeg-audio", &words, stdin);
        assert!(told.why.contains(odd), "{}", told.why);
        assert!(told.events.is_empty() && !desk.0.join("new.m4a").exists());
    }
}

/// A playlist and a list of parts name other files, whatever their own name is.
#[test]
fn a_file_that_names_others_opens_none_of_them() {
    if real("a_file_that_names_others_opens_none_of_them").is_none() {
        return;
    }
    let desk = Desk::new("media-lists");
    secret(&desk.0);
    let hls = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\nsecret.ts\n#EXT-X-ENDLIST\n";
    let dash =
        "<?xml version=\"1.0\"?><MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" \
                mediaPresentationDuration=\"PT4S\"><Period><AdaptationSet mimeType=\"video/mp2t\">\
                <Representation id=\"1\" bandwidth=\"1\"><BaseURL>secret.ts</BaseURL>\
                </Representation></AdaptationSet></Period></MPD>";
    let list = "ffconcat version 1.0\nfile secret.ts\n";
    for (name, text) in [("a.m3u8", hls), ("b.mp4", list), ("c.mpd", dash)] {
        fs::write(desk.0.join(name), text).unwrap();
        // Not every ffmpeg is built with a reader of DASH.
        if name != "c.mpd" {
            made(&desk.0, &["-i", name, "-frames:v", "1", "sprung.png"]);
            fs::remove_file(desk.0.join("sprung.png")).unwrap();
        }
        refused_by_all(&desk, name);
    }
    // The same as a name on the command line, where ffmpeg takes it for an order.
    for name in [
        "concat:secret.ts|secret.ts",
        "subfile,,start,0,end,0,,:secret.ts",
    ] {
        made(&desk.0, &["-i", name, "-frames:v", "1", "sprung.png"]);
        fs::remove_file(desk.0.join("sprung.png")).unwrap();
        let input = format!("input={name}");
        let told = desk.run("ffmpeg-picture", &[&input, "output=new.png"], b"");
        assert!(told.why.contains("No such file"), "{}", told.why);
        assert!(!desk.0.join("new.png").exists());
    }
}

#[test]
fn nobody_is_called() {
    if real("nobody_is_called").is_none() {
        return;
    }
    let desk = Desk::new("media-calls");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let called = || {
        // Whoever called and hung up is still in the queue.
        let calls = std::iter::from_fn(|| listener.accept().ok());
        calls.count()
    };
    let to = format!("http://{}/a.ts", listener.local_addr().unwrap());
    let hls = format!("#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\n{to}\n#EXT-X-ENDLIST\n");
    fs::write(desk.0.join("a.m3u8"), hls).unwrap();
    // A local playlist reaches the network once somebody allows that, as many a guide says. The listener
    // never answers, so it gives up after a second.
    let open = [
        "-protocol_whitelist",
        "file,http,tcp",
        "-rw_timeout",
        "1000000",
    ];
    plain(
        &desk.0,
        &[&open[..], &["-i", "a.m3u8", "-f", "null", "-"]].concat(),
    );
    assert!(called() > 0);
    plain(
        &desk.0,
        &["-rw_timeout", "1000000", "-i", &to, "-f", "null", "-"],
    );
    assert!(called() > 0);
    refused_by_all(&desk, "a.m3u8");
    let told = desk.run("ffmpeg-probe", &[&format!("input={to}")], b"");
    assert!(told.why.contains("No such file"), "{}", told.why);
    assert_eq!(called(), 0);
}

/// Put something else in the place of what the box at the end of this way holds behind its count, and make
/// every box around it as large as it is then.
fn replace(film: &mut Vec<u8>, way: &[&[u8; 4]], with: &[u8]) {
    let (mut from, mut boxes) = (0, Vec::new());
    for name in way {
        let size = |film: &[u8], at: usize| {
            u32::from_be_bytes(film[at..at + 4].try_into().unwrap()) as usize
        };
        while &film[from + 4..from + 8] != *name {
            from += size(film, from);
        }
        boxes.push((from, size(film, from)));
        from += 8;
    }
    let (start, size) = *boxes.last().unwrap();
    // A version and a count stand before the entries.
    let (first, end) = (start + 16, start + size);
    film.splice(first..end, with.iter().copied());
    for (at, size) in boxes {
        let size = (size + with.len() - (end - first)) as u32;
        film[at..at + 4].copy_from_slice(&size.to_be_bytes());
    }
}

/// An entry that says that the samples lie in another file, in the form of an old Macintosh.
fn alias(path: &str) -> Vec<u8> {
    // The name of the volume and of the file, which nobody needs, and the levels between the folders.
    let mut rest = vec![0; 10 + 1 + 27 + 12 + 1 + 63 + 16 + 4 + 16];
    let path: Vec<u8> = path.bytes().collect();
    // The whole path, and the end of the list.
    rest.extend(2u16.to_be_bytes());
    rest.extend((path.len() as u16).to_be_bytes());
    rest.extend(&path);
    rest.extend(vec![0; path.len() % 2]);
    rest.extend([0xff, 0xff, 0, 0]);
    let mut all = ((12 + rest.len()) as u32).to_be_bytes().to_vec();
    all.extend(b"alis\0\0\0\0");
    all.extend(rest);
    all
}

/// A QuickTime file is of a format that is allowed, and can still say that its samples lie elsewhere.
#[test]
fn a_film_whose_samples_lie_in_another_file_does_not_get_them() {
    if real("a_film_whose_samples_lie_in_another_file_does_not_get_them").is_none() {
        return;
    }
    let desk = Desk::new("media-alias");
    let words = ["-f", "lavfi", "-i", TONE, "-c:a", "pcm_s16le", "secret.mov"];
    made(&desk.0, &words);
    let secret = fs::read(desk.0.join("secret.mov")).unwrap();
    let samples = place(&secret, b"mdat") + 4;
    let wanted = &secret[samples + 1000..samples + 1064];
    let mut hostile = secret.clone();
    let end = place(&secret, b"moov") - 4;
    hostile[samples..end].fill(0);
    let path = desk.0.join("secret.mov").canonicalize().unwrap();
    let way = [b"moov", b"trak", b"mdia", b"minf", b"dinf", b"dref"];
    replace(&mut hostile, &way, &alias(path.to_str().unwrap()));
    fs::write(desk.0.join("film.mov"), &hostile).unwrap();
    let holds = |file: &str| {
        let bytes = fs::read(desk.0.join(file)).unwrap();
        bytes.windows(wanted.len()).any(|part| part == wanted)
    };
    assert!(holds("secret.mov") && !holds("film.mov"));
    let open = [
        "-enable_drefs",
        "1",
        "-use_absolute_path",
        "1",
        "-i",
        "film.mov",
    ];
    made(
        &desk.0,
        &[&open[..], &["-c", "copy", "sprung.mkv"]].concat(),
    );
    assert!(holds("sprung.mkv"), "the trap is none");
    let words = ["input=film.mov", "output=new.mkv", "length=4"];
    let told = desk.run("ffmpeg-cut", &words, b"");
    assert_eq!(told.code, Some(0), "{:?}", told.events);
    assert!(!holds("new.mkv"));
    let said = told.lines("stderr").join("\n");
    assert!(said.contains("external"), "{said}");
}

/// `FFREPORT` makes ffmpeg write a file wherever it says.
#[test]
fn a_variable_of_the_user_writes_no_report() {
    if real("a_variable_of_the_user_writes_no_report").is_none() {
        return;
    }
    let desk = Desk::new("media-report");
    film(&desk.0);
    let report = desk.0.join("report.log");
    let set = format!("file={}", report.display());
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg
        .args(["-v", "error", "-version"])
        .env("FFREPORT", &set);
    assert!(ffmpeg.output().unwrap().status.success());
    fs::remove_file(&report).unwrap();
    let mut command = desk.command();
    command.env("FFREPORT", &set);
    command.args(["arsenal", "local", "ffmpeg-audio"]);
    command.args(["input=film.mp4", "output=new.m4a"]);
    let out = command.stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success());
    assert!(desk.0.join("new.m4a").exists() && !report.exists());
}

/// 72 million pixels from a few kilobytes.
#[test]
fn a_picture_that_is_too_large_is_not_unpacked() {
    if real("a_picture_that_is_too_large_is_not_unpacked").is_none() {
        return;
    }
    let desk = Desk::new("media-large");
    let words = [
        "-f",
        "lavfi",
        "-i",
        "color=s=9000x8000:r=1",
        "-frames:v",
        "1",
    ];
    let codec = ["-pix_fmt", "gray", "-c:v", "ffv1", "large.mkv"];
    made(&desk.0, &[&words[..], &codec].concat());
    assert!(fs::metadata(desk.0.join("large.mkv")).unwrap().len() < 200_000);
    made(&desk.0, &["-i", "large.mkv", "-f", "null", "-"]);
    for (job, new) in [("ffmpeg-picture", "new.png"), ("ffmpeg-convert", "new.mp4")] {
        let output = format!("output={new}");
        let told = desk.run(job, &["input=large.mkv", &output], b"");
        assert_ne!(told.code, Some(0));
        assert!(!desk.0.join(new).exists());
    }
}

#[test]
fn a_new_file_is_never_written_over_another() {
    let desk = Desk::with("media-over", "ffmpeg", ": > $D/started; echo new");
    fs::write(desk.0.join("film.mp4"), "old").unwrap();
    std::os::unix::fs::symlink(desk.0.join("aim"), desk.0.join("link.mp4")).unwrap();
    for name in ["film.mp4", "link.mp4", "./home/../film.mp4"] {
        let output = format!("output={name}");
        let told = desk.run("ffmpeg-convert", &["input=film.mp4", &output], b"");
        assert!(told.why.contains("File exists"), "{}", told.why);
        assert_eq!(told.code, Some(1));
    }
    let words = ["input=film.mp4", "output=gone/new.mp4"];
    let told = desk.run("ffmpeg-convert", &words, b"");
    assert!(told.why.contains("the new file "), "{}", told.why);
    // Only judged, nothing is made either.
    let words = ["input=film.mp4", "output=new.mp4", "--plan"];
    desk.run("ffmpeg-convert", &words, b"");
    assert!(!desk.0.join("new.mp4").exists());
    assert!(!desk.0.join("aim").exists() && !desk.0.join("started").exists());
    assert_eq!(fs::read(desk.0.join("film.mp4")).unwrap(), b"old");
}

/// The program is a script here, so that each end comes when it should.
#[test]
fn a_part_of_a_file_is_not_left_behind() {
    let run = |name: &str, script: &str, more: &[&str]| -> (Desk, Told) {
        let desk = Desk::with(name, "ffmpeg", script);
        fs::write(desk.0.join("film.mp4"), "film").unwrap();
        let words = [&["input=film.mp4", "output=new.mp4"], more].concat();
        let told = desk.run("ffmpeg-convert", &words, b"");
        (desk, told)
    };
    let whole = "/bin/cat; echo said >&2; /usr/bin/env > $D/env";
    let (desk, told) = run("media-whole", whole, &[]);
    assert_eq!(told.code, Some(0), "{:?}", told.events);
    assert_eq!(told.lines("stderr"), ["said"]);
    assert_eq!(fs::read(desk.0.join("new.mp4")).unwrap(), b"film");
    assert!(!fs::read_to_string(desk.0.join("env"))
        .unwrap()
        .contains("SECRET"));
    let forever = "echo part; exec /bin/sleep 60";
    // A hole of more than 4 GiB takes no room.
    let large = "/bin/dd if=/dev/zero bs=1 count=1 seek=4294967296 2>/dev/null; exec /bin/sleep 60";
    let instead = "echo part; /bin/rm $D/new.mp4; echo other > $D/new.mp4; exit 1";
    let nothing = "it ended without an error and wrote nothing into the new file";
    for (name, script, more, why) in [
        ("media-failed", "echo part; exit 183", &[][..], None),
        ("media-nothing", "exit 0", &[], Some(nothing)),
        (
            "media-time",
            forever,
            &["--seconds", "1"],
            Some("stopped, its time is over"),
        ),
        (
            "media-large-file",
            large,
            &[],
            Some("stopped, its file grew over 4 GiB"),
        ),
        ("media-instead", instead, &[], None),
    ] {
        let (desk, told) = run(name, script, more);
        assert_ne!(told.code, Some(0), "{name}");
        match why {
            Some(why) => assert_eq!(told.end(), &json!({ "event": "failed", "why": why })),
            None => assert_eq!(told.end()["event"], "exited", "{name}"),
        }
        // One that somebody else put there is not removed.
        let left = fs::read_to_string(desk.0.join("new.mp4")).ok();
        let other = (name == "media-instead").then(|| "other\n".to_string());
        assert_eq!(left, other, "{name}");
    }
}

/// `ffmpeg-convert` in a shell that lets it have this many open files.
fn narrow(desk: &Desk, most: u32, guarded: &[&str]) -> Command {
    let weapon = desk.command();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "ulimit -n $1 && shift && exec \"$@\"", "sh"]);
    command.arg(most.to_string()).arg(weapon.get_program());
    command.args(weapon.get_args()).args(guarded);
    let set = weapon.get_envs();
    command.envs(set.filter_map(|(name, value)| Some((name, value?))));
    command.args(["arsenal", "local", "ffmpeg-convert"]);
    command.args(["input=film.mp4", "output=new.mp4"]);
    command.current_dir(&desk.0).stdin(Stdio::null());
    command
}

/// A system that gives weapon too few open files refuses at one step after another. Whichever it is, the
/// user hears it, and neither a new file nor the folder of the run stays.
#[test]
fn a_job_without_enough_open_files_leaves_nothing() {
    let desk = Desk::with("media-descriptors", "ffmpeg", "exec /bin/cat");
    fs::write(desk.0.join("film.mp4"), "film").unwrap();
    let new = desk.0.join("new.mp4");
    for most in 6..99 {
        let out = narrow(&desk, most, &[]).output().unwrap();
        let why = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
        let mut left = fs::read_dir(desk.0.join("tmp")).unwrap();
        assert!(left.next().is_none(), "{most}: {why}");
        if out.status.success() {
            assert_eq!(fs::read(&new).unwrap(), b"film");
            return;
        }
        assert!(why.contains("open files"), "{most}: {why}");
        assert!(!new.exists(), "{most}: {why}");
    }
    panic!("99 open files are not enough");
}

/// The same for the guard alone, which starts the program: it gets both files and the word to begin from
/// this test, in the place of the first process, and the program runs only when everything is there.
#[test]
fn a_guard_without_enough_open_files_starts_nothing() {
    let desk = Desk::with("media-guard", "ffmpeg", ": > $D/started; exec /bin/cat");
    let (film, new) = (desk.0.join("film.mp4"), desk.0.join("new.mp4"));
    fs::write(&film, "film").unwrap();
    for most in 6..99 {
        let (ours, theirs) = UnixStream::pair().unwrap();
        for file in [File::open(&film), File::create(&new)] {
            let file = file.unwrap();
            let files = [file.as_fd()];
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut with = SendAncillaryBuffer::new(&mut space);
            with.push(SendAncillaryMessage::ScmRights(&files));
            sendmsg(&ours, &[IoSlice::new(b"i")], &mut with, SendFlags::empty()).unwrap();
        }
        (&ours).write_all(b"g").unwrap();
        let mut guard = narrow(&desk, most, &["--guarded"]);
        let out = guard.stdin(OwnedFd::from(theirs)).output().unwrap();
        let why = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
        let started = desk.0.join("started").exists();
        let mut left = fs::read_dir(desk.0.join("tmp")).unwrap();
        assert!(left.next().is_none(), "{most}: {why}");
        if out.status.success() {
            assert!(started && fs::read(&new).unwrap() == b"film");
            return;
        }
        assert!(!started, "{most}: {why}");
    }
    panic!("99 open files are not enough");
}

/// Whoever presses Ctrl-C is not left with a half film, nor with an ffmpeg that goes on.
#[test]
fn a_job_that_is_stopped_leaves_nothing() {
    let script = "echo $$ > $D/pid; echo part; exec /bin/sleep 60";
    let desk = Desk::with("media-stopped", "ffmpeg", script);
    fs::write(desk.0.join("film.mp4"), "film").unwrap();
    let mut command = desk.command();
    command.args(["arsenal", "local", "ffmpeg-convert"]);
    command.args(["input=film.mp4", "output=new.mp4", "--seconds", "3600"]);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    let mut weapon = command.stderr(Stdio::null()).spawn().unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    let pid = loop {
        let pid = fs::read_to_string(desk.0.join("pid")).unwrap_or_default();
        if pid.ends_with('\n') {
            break pid;
        }
        assert!(Instant::now() < until, "it did not start");
        std::thread::sleep(Duration::from_millis(50));
    };
    let signal = |signal: &str, pid: &str| {
        let mut kill = Command::new("/bin/kill");
        kill.args([signal, pid.trim()]).stderr(Stdio::null());
        kill.status().unwrap().success()
    };
    assert!(signal("-INT", &weapon.id().to_string()));
    assert!(!weapon.wait().unwrap().success());
    assert!(!signal("-0", &pid) && !desk.0.join("new.mp4").exists());
}

#[test]
fn a_time_is_longer_only_for_what_makes_a_file() {
    let desk = Desk::with("media-seconds", "ffmpeg", ": > $D/started");
    fs::write(desk.0.join("film.mp4"), "film").unwrap();
    let job = ["input=film.mp4", "output=new.mp4", "--seconds", "3601"];
    let told = desk.run("ffmpeg-convert", &job, b"");
    assert!(told.why.contains("runs 1 to 3600 seconds"), "{}", told.why);
    let probe = ["input=film.mp4", "--seconds", "61"];
    let told = desk.run("ffmpeg-probe", &probe, b"");
    assert!(told.why.contains("runs 1 to 60 seconds"), "{}", told.why);
    assert!(!desk.0.join("new.mp4").exists() && !desk.0.join("started").exists());
}

/// A guard that somebody starts by hand gets the film, but no file to write into.
#[test]
fn a_guard_without_a_new_file_starts_nothing() {
    let desk = Desk::with("media-hand", "ffmpeg", ": > $D/started");
    fs::write(desk.0.join("film.mp4"), "film").unwrap();
    let (ours, theirs) = UnixStream::pair().unwrap();
    (&ours).write_all(b"xx").unwrap();
    let mut command = desk.command();
    command.args(["--guarded", "arsenal", "local", "ffmpeg-convert"]);
    command.args(["input=film.mp4", "output=new.mp4"]);
    command.stdin(Stdio::from(OwnedFd::from(theirs)));
    let out = command.output().unwrap();
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(why.contains("did not arrive"), "{why}");
    assert!(!desk.0.join("started").exists() && !desk.0.join("new.mp4").exists());
}

#[test]
fn the_codes_of_ffmpeg_are_explained() {
    let Some(version) = real("the_codes_of_ffmpeg_are_explained") else {
        return;
    };
    let desk = Desk::new("media-codes");
    film(&desk.0);
    fs::write(desk.0.join("junk.mp4"), "no film").unwrap();
    let mute = ["-i", "film.mp4", "-c", "copy", "-an", "mute.mp4"];
    made(&desk.0, &mute);
    fs::write(
        desk.0.join("list.mp4"),
        "ffconcat version 1.0\nfile film.mp4\n",
    )
    .unwrap();
    for (input, code, means) in [
        ("junk.mp4", 183, "is damaged, or of none of the formats"),
        ("mute.mp4", 234, "no such picture or sound"),
        ("list.mp4", 234, "a format that names other files"),
    ] {
        let words = [&*format!("input={input}"), "output=new.m4a"];
        let told = desk.run("ffmpeg-audio", &words, b"");
        let said = told.end()["means"].as_str().unwrap();
        if version >= 7 {
            assert_eq!(told.code, Some(code), "{input}");
            assert!(said.contains(means), "{input}: {said}");
        } else {
            assert_ne!(told.code, Some(0), "{input}");
        }
        // The program says more than its code.
        assert!(!told.lines("stderr").is_empty(), "{input}");
    }
    if version >= 7 {
        let unknown = plain(&desk.0, &["-i", "film.mp4", "-c:v", "no-such", "x.mp4"]);
        assert_eq!(unknown.status.code(), Some(8));
    }
    // After its end a film has no picture. ffmpeg itself ends with 0 and an empty file.
    let words = ["input=film.mp4", "output=new.png", "at=100"];
    let told = desk.run("ffmpeg-picture", &words, b"");
    assert!(told.end()["why"]
        .as_str()
        .unwrap()
        .contains("wrote nothing"));
    assert!(!desk.0.join("new.png").exists());
}

/// The owner decided it with jq and git: each other door needs a decision of its own (ADR 0027).
#[test]
fn a_job_is_reached_from_the_command_line_only() {
    let desk = Desk::with("media-doors", "ffmpeg", ": > $D/started");
    let weapon = Weapon::serve(desk.0.clone());
    for tool in ["ffmpeg-probe", "ffmpeg-convert"] {
        let input = json!({ "tool": tool, "target": "example.com" });
        let doors = weapon.everywhere("lookup", &input, &["lookup", tool, "example.com"]);
        for told in doors {
            let why = told.expect_err(tool);
            assert!(why.contains("only from the command line"), "{why}");
        }
    }
    assert!(!desk.0.join("started").exists());
}
