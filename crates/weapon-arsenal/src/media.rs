//! What ffmpeg may do with a film or a recording on this machine: five jobs, each a program of the
//! catalog.
//!
//! A media file is input from somebody else, and some of them name further files or addresses that ffmpeg
//! then opens. So it may read a few formats that hold everything themselves, and through the one way
//! `fd:`, which is the file that weapon opened for it. ADR 0029 says what closes what.

use crate::catalog::Arg::{Fixed, Takes};
use crate::catalog::{Exit, Gives, LeftOut, Mode, Tool};
use crate::param::{Kind, Param, Source, Spelling, Words};
use crate::parse;

/// What weapon opened, as ffmpeg calls its stdin in front of `-i` and its stdout behind the options.
/// Unlike `pipe:` it can be searched back and forth. ffmpeg before 6.0 does not know it.
const OPEN: &str = "fd:";

/// The formats that hold everything themselves. What lists other files, such as `hls`, `dash`, `concat`
/// or `sdp`, is missing, and so is a device.
const FORMATS: &str = "mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac";

/// The most pixels of one picture, 2^26. One of 8K has half of it.
const PIXELS: &str = "67108864";

const INPUT: Param = Param {
    name: "input",
    kind: Kind::InFile,
    source: Source::Caller,
    spelling: Spelling::Opened,
    unit: None,
    min: None,
    max: None,
    default: None,
    required: false,
    repeatable: false,
    conflicts: &[],
    help: Words {
        en: "The film or recording; without it, the file that stdin comes from, never a pipe",
        cs: "Film nebo nahrávka; bez něj soubor, ze kterého jde stdin, nikdy roura",
    },
};

const OUTPUT: Param = Param {
    name: "output",
    kind: Kind::OutFile,
    required: true,
    ..INPUT
};

const MP4: Param = Param {
    spelling: Spelling::Created(".mp4"),
    help: Words {
        en: "The new file, which ends with `.mp4`; one that exists is refused",
        cs: "Nový soubor s koncovkou `.mp4`; existující se odmítne",
    },
    ..OUTPUT
};

const SECONDS: Param = Param {
    kind: Kind::Int,
    unit: Some("seconds"),
    // 100 hours.
    max: Some(360_000),
    ..INPUT
};

const HEIGHT: Param = Param {
    name: "height",
    kind: Kind::Int,
    // Never larger than it is, the width follows, and both are even, as H.264 needs it.
    spelling: Spelling::Around(r"scale=-2:2*trunc(min(ih\,", ")/2)"),
    unit: Some("pixels"),
    min: Some(2),
    max: Some(4320),
    default: Some("2160"),
    help: Words {
        en: "The most lines of pixels in the picture, which is never enlarged; without it, 2160",
        cs: "Nejvýš kolik řádků pixelů má obraz, který se nikdy nezvětší; bez nich 2160",
    },
    ..INPUT
};

/// What stands before the input of ffmpeg, and after it what every job leaves out. The jobs put their
/// own options around these.
macro_rules! job {
    ($(=> $early:expr;)? $($own:expr),+ $(,)?) => {
        &[
            // Its stdin is the film, not somebody at the keys.
            Fixed("-nostdin"),
            Fixed("-hide_banner"),
            Fixed("-nostats"),
            Fixed("-loglevel"),
            Fixed("warning"),
            Fixed("-filter_threads"),
            Fixed("1"),
            Fixed("-protocol_whitelist"),
            Fixed("fd"),
            Fixed("-format_whitelist"),
            Fixed(FORMATS),
            Fixed("-max_pixels"),
            Fixed(PIXELS),
            Fixed("-threads"),
            Fixed("2"),
            $(Takes($early),)?
            Fixed("-i"),
            Fixed(OPEN),
            Takes(INPUT),
            Fixed("-map_metadata"),
            Fixed("-1"),
            Fixed("-map_chapters"),
            Fixed("-1"),
            Fixed("-sn"),
            Fixed("-dn"),
            $($own),+
        ]
    };
}

const LINES: &[Gives] = &[Gives {
    name: "line",
    kind: Kind::Text,
}];

const EXITS: &[Exit] = &[
    Exit {
        code: Some(0),
        means:
            "It ended by itself; what it could not read of a damaged file is missing in the new \
                one, and the error output says so",
    },
    Exit {
        code: Some(8),
        means: "This ffmpeg has no such option or encoder, such as one built without x264",
    },
    Exit {
        code: Some(183),
        means: "The input is damaged, or of none of the formats that weapon lets ffmpeg read",
    },
    Exit {
        code: Some(234),
        means:
            "The input has no such picture or sound, or it is of a format that names other files",
    },
    Exit {
        code: None,
        means: "The program failed; its error output says why, and ffmpeg 6.0 has no other code \
                than 1",
    },
];

const FILES: LeftOut = LeftOut {
    flags:
        "-report -progress -vstats -vstats_file -sdp_file -passlogfile -dump_attachment -attach \
            -print_graphs_file -stats_enc_pre -stats_enc_post -stats_mux_pre \
            -fpre -vpre -apre -spre -pre",
    why: "It reads or writes a further file",
};

const FILTERS: LeftOut = LeftOut {
    flags: "-filter -af -filter_complex -lavfi -bsf",
    why: "A filter of your own could read files, and load programs and models; weapon writes the one \
          it needs itself",
};

const OPENS: LeftOut = LeftOut {
    flags: "-protocol_blacklist -enable_drefs -use_absolute_path -safe -codec_whitelist -sources \
            -sinks -hwaccel -init_hw_device",
    why: "It changes what ffmpeg may open, and that is fixed",
};

const PLACE: LeftOut = LeftOut {
    flags: "-y -n -fs -timelimit -max_alloc",
    why: "weapon makes the new file itself, never over another one, and bounds the run itself",
};

const CHOICES: LeftOut = LeftOut {
    flags: "-aspect -r -b -q -ac -ar -vn -an -metadata -disposition -program -stream_loop \
            -itsoffset -copyts -shortest -re -force_key_frames -pass -tag -xerror",
    why: "It changes what is made; that needs a parameter of its own and is not built",
};

const LISTS: LeftOut = LeftOut {
    flags: "-version -buildconf -formats -codecs -decoders -encoders -bsfs -protocols -filters \
            -pix_fmts -layouts -sample_fmts -L -h",
    why: "It tells of the program and not of the input",
};

const LEFT_OUT: &[LeftOut] = &[FILES, FILTERS, OPENS, PLACE, CHOICES, LISTS];

pub(crate) const PROBE: Tool = Tool {
    id: "ffmpeg-probe",
    program: "ffprobe",
    mode: Mode::Local,
    about: "What a film or recording holds, as JSON: format, length, pictures and sound",
    args: &[
        Fixed("-hide_banner"),
        Fixed("-loglevel"),
        Fixed("warning"),
        Fixed("-protocol_whitelist"),
        Fixed("fd"),
        Fixed("-format_whitelist"),
        Fixed(FORMATS),
        Fixed("-max_pixels"),
        Fixed(PIXELS),
        Fixed("-threads"),
        Fixed("2"),
        Fixed("-show_format"),
        Fixed("-show_streams"),
        Fixed("-of"),
        Fixed("json=compact=1"),
        Fixed("-i"),
        Fixed(OPEN),
        Takes(INPUT),
    ],
    env: &[],
    gives: LINES,
    exits: &[
        Exit {
            code: Some(0),
            means: "It ended by itself",
        },
        Exit {
            code: Some(1),
            means: "It cannot read the input: damaged, or of none of the formats that weapon lets \
                    it read; the error output says which",
        },
        Exit {
            code: None,
            means: "The program failed",
        },
    ],
    leaves_out: &[
        LeftOut {
            flags: "-o -show_data -show_data_hash",
            why: "It writes a file, or what the streams hold",
        },
        LeftOut {
            flags:
                "-f -protocol_blacklist -enable_drefs -use_absolute_path -safe -codec_whitelist \
                    -sources -sinks",
            why: "It changes what ffprobe may open, and that is fixed",
        },
        LeftOut {
            flags: "-show_packets -show_frames -show_chapters -show_programs -show_stream_groups \
                    -show_entries -select_streams -read_intervals -count_frames -count_packets \
                    -show_log",
            why:
                "It tells more or less than the format and its streams; that needs a parameter of \
                  its own and is not built",
        },
        LeftOut {
            flags: "-output_format -print_format -unit -prefix -byte_binary_prefix -sexagesimal \
                    -pretty",
            why: "It changes the form of the output, which stays JSON",
        },
        LeftOut {
            flags: "-version -buildconf -formats -codecs -protocols -show_program_version \
                    -show_library_versions -show_versions -show_pixel_formats -L -h",
            why: "It tells of the program and not of the input",
        },
    ],
    reader: parse::unread,
};

pub(crate) const CONVERT: Tool = Tool {
    id: "ffmpeg-convert",
    program: "ffmpeg",
    about: "A film as an MP4 that plays nearly everywhere (H.264 and AAC), smaller if you like",
    args: job!(
        Fixed("-map"),
        Fixed("0:V:0"),
        Fixed("-map"),
        Fixed("0:a:0?"),
        Fixed("-vf"),
        Takes(HEIGHT),
        Fixed("-c:v"),
        Fixed("libx264"),
        Fixed("-pix_fmt"),
        Fixed("yuv420p"),
        Takes(Param {
            name: "quality",
            kind: Kind::Int,
            spelling: Spelling::Flag("-crf"),
            min: Some(16),
            max: Some(40),
            default: Some("23"),
            help: Words {
                en: "How much is lost: 16 little and a large file, 40 much; without it, 23",
                cs: "Kolik se ztratí: 16 málo a velký soubor, 40 hodně; bez ní 23",
            },
            ..INPUT
        }),
        Fixed("-c:a"),
        Fixed("aac"),
        Fixed("-threads"),
        Fixed("2"),
        Fixed("-f"),
        Fixed("mp4"),
        Fixed(OPEN),
        Takes(MP4),
    ),
    gives: LINES,
    exits: EXITS,
    leaves_out: LEFT_OUT,
    ..PROBE
};

pub(crate) const CUT: Tool = Tool {
    id: "ffmpeg-cut",
    about: "A part of a film or recording as it is, without loss, as Matroska",
    args: job!(
        => Param {
            name: "from",
            spelling: Spelling::Flag("-ss"),
            default: Some("0"),
            help: Words {
                en: "The second where the part begins; a film begins at the key picture before it. Without it, \
                     at the start",
                cs: "Sekunda, kde část začíná; film začne klíčovým snímkem před tím. Bez ní od začátku",
            },
            ..SECONDS
        };
        Takes(Param {
            name: "length",
            spelling: Spelling::Flag("-t"),
            min: Some(1),
            required: true,
            help: Words {
                en: "How many seconds the part has",
                cs: "Kolik má část sekund",
            },
            ..SECONDS
        }),
        Fixed("-map"),
        Fixed("0:V?"),
        Fixed("-map"),
        Fixed("0:a?"),
        Fixed("-c"),
        Fixed("copy"),
        Fixed("-f"),
        Fixed("matroska"),
        Fixed(OPEN),
        Takes(Param {
            spelling: Spelling::Created(".mkv"),
            help: Words {
                en: "The new file, which ends with `.mkv`; one that exists is refused",
                cs: "Nový soubor s koncovkou `.mkv`; existující se odmítne",
            },
            ..OUTPUT
        }),
    ),
    ..CONVERT
};

pub(crate) const AUDIO: Tool = Tool {
    id: "ffmpeg-audio",
    about: "The first sound track alone, as AAC in an M4A file",
    args: job!(
        Fixed("-map"),
        Fixed("0:a:0"),
        Fixed("-c:a"),
        Fixed("aac"),
        Fixed("-f"),
        Fixed("mp4"),
        Fixed(OPEN),
        Takes(Param {
            spelling: Spelling::Created(".m4a"),
            help: Words {
                en: "The new file, which ends with `.m4a`; one that exists is refused",
                cs: "Nový soubor s koncovkou `.m4a`; existující se odmítne",
            },
            ..OUTPUT
        }),
    ),
    ..CONVERT
};

pub(crate) const PICTURE: Tool = Tool {
    id: "ffmpeg-picture",
    about: "One still picture of a film, as PNG",
    args: job!(
        => Param {
            name: "at",
            spelling: Spelling::Flag("-ss"),
            default: Some("0"),
            help: Words {
                en: "The second of the film that the picture shows; without it, the first picture",
                cs: "Sekunda filmu, ze které snímek je; bez ní první snímek",
            },
            ..SECONDS
        };
        Fixed("-map"),
        Fixed("0:V:0"),
        Fixed("-vf"),
        Takes(HEIGHT),
        Fixed("-frames:v"),
        Fixed("1"),
        Fixed("-c:v"),
        Fixed("png"),
        Fixed("-f"),
        Fixed("image2pipe"),
        Fixed(OPEN),
        Takes(Param {
            spelling: Spelling::Created(".png"),
            help: Words {
                en: "The new file, which ends with `.png`; one that exists is refused",
                cs: "Nový soubor s koncovkou `.png`; existující se odmítne",
            },
            ..OUTPUT
        }),
    ),
    ..CONVERT
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{get, Plan, Wrapped, STDIN};
    use crate::param::Given;

    const JOBS: [(&str, &str); 4] = [
        ("ffmpeg-convert", "/b.mp4"),
        ("ffmpeg-cut", "/b.mkv"),
        ("ffmpeg-audio", "/b.m4a"),
        ("ffmpeg-picture", "/b.png"),
    ];

    fn plan(id: &str, given: Given) -> Result<Plan, String> {
        Wrapped::plan(get(id)?, None, given, None)
    }

    #[test]
    fn the_command_line_of_every_job_is_pinned() {
        let shut = "-protocol_whitelist fd -format_whitelist \
                    mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2";
        let before =
            format!("-nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 {shut}");
        let less = "-map_metadata -1 -map_chapters -1 -sn -dn";
        let film = "-c:v libx264 -pix_fmt yuv420p -crf";
        let end = "-c:a aac -threads 2 -f mp4 fd:";
        let scale = |most| format!(r"-vf scale=-2:2*trunc(min(ih\,{most})/2)");
        for (id, given, wanted) in [
            (
                "ffmpeg-probe",
                &[("input", "/a b.mp4")][..],
                format!(
                    "-hide_banner -loglevel warning {shut} -show_format -show_streams -of \
                     json=compact=1 -i fd:"
                ),
            ),
            (
                "ffmpeg-convert",
                &[("output", "/b.mp4")],
                format!(
                    "{before} -i fd: {less} -map 0:V:0 -map 0:a:0? {} {film} 23 {end}",
                    scale(2160)
                ),
            ),
            (
                "ffmpeg-convert",
                &[("output", "/b.mp4"), ("height", "0720"), ("quality", "30")],
                format!(
                    "{before} -i fd: {less} -map 0:V:0 -map 0:a:0? {} {film} 30 {end}",
                    scale(720)
                ),
            ),
            (
                "ffmpeg-cut",
                &[("output", "/b.mkv"), ("from", "90"), ("length", "5")],
                format!(
                    "{before} -ss 90 -i fd: {less} -t 5 -map 0:V? -map 0:a? -c copy -f matroska fd:"
                ),
            ),
            (
                "ffmpeg-audio",
                &[("output", "/b.m4a")],
                format!("{before} -i fd: {less} -map 0:a:0 -c:a aac -f mp4 fd:"),
            ),
            (
                "ffmpeg-picture",
                &[("output", "/b.png"), ("at", "3")],
                format!(
                    "{before} -ss 3 -i fd: {less} -map 0:V:0 {} -frames:v 1 -c:v png -f image2pipe fd:",
                    scale(2160)
                ),
            ),
        ] {
            let plan = plan(id, given).unwrap();
            assert_eq!(plan.argv.join(" "), wanted, "{id}");
            // The paths are for weapon alone, and nothing is added to the empty environment.
            let of = |name| given.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
            assert_eq!(plan.input.as_deref(), of("input").or(Some(STDIN)));
            assert_eq!(plan.output.as_deref(), of("output"));
            assert!(plan.handed && plan.env.is_empty());
        }
    }

    #[test]
    fn nothing_but_a_number_and_two_paths_is_taken() {
        for (id, _) in JOBS {
            let why = plan(id, &[("length", "1")][..usize::from(id == "ffmpeg-cut")]).unwrap_err();
            assert!(why.ends_with("needs `output`"), "{why}");
            for odd in ["/b.sh", "/b", "-b.mp4", "/b.mp4\n"] {
                let given = [("output", odd), ("length", "1")];
                let given = &given[..1 + usize::from(id == "ffmpeg-cut")];
                let why = plan(id, given).unwrap_err();
                assert!(why.contains("as `output`"), "{id}: {why}");
            }
        }
        for (id, name, odd) in [
            ("ffmpeg-convert", "height", "720,movie=/etc/hosts"),
            ("ffmpeg-convert", "height", "4321"),
            ("ffmpeg-convert", "height", "0"),
            ("ffmpeg-convert", "quality", "15"),
            ("ffmpeg-cut", "from", "0:01"),
            ("ffmpeg-cut", "length", "0"),
            ("ffmpeg-picture", "at", "-1"),
            ("ffmpeg-picture", "at", "360001"),
        ] {
            let why = plan(id, &[(name, odd)]).unwrap_err();
            assert!(why.contains(&format!("as `{name}`")), "{odd}: {why}");
        }
        for name in ["filter", "vf", "-vf", "codec", "env"] {
            let why = plan("ffmpeg-convert", &[(name, "1")]).unwrap_err();
            assert!(why.contains("has no parameter"), "{why}");
        }
    }

    #[test]
    fn a_job_has_longer_than_a_read() {
        for (id, _) in JOBS {
            assert_eq!(get(id).unwrap().longest(), crate::gate::LONGEST_JOB);
        }
        for id in ["ffmpeg-probe", "jq", "git-log"] {
            assert_eq!(get(id).unwrap().longest(), crate::gate::LONGEST);
        }
        assert_eq!(get("ffmpeg-cut").unwrap().means(183), Some(EXITS[2].means));
    }
}
