# Cases: from the material to the report

*[Česky](cases.cs.md)*

A case holds what a client handed over, what is said about it, who reviewed that, and what is still not known. Its
end is a report that names the source of every statement. Why it is built this way stands in
[ADR 0018](adr/0018-a-case-is-a-journal-beside-the-log.md), and how it is proved to somebody else in
[ADR 0023](adr/0023-an-export-is-verified-without-weapon.md). [ADR 0025](adr/0025-an-image-is-taken-over-and-copied-when-whole.md) says it for images and recordings.

```sh
weapon case open "Constructed threat" --question "What was sent?" --client "Example Ltd" --service extortion --synthetic
weapon case add CASE mail.eml --source "the client" --media message/rfc822
weapon case read CASE a1 mail                      # the headers, the text and the attachments become a2, a3, …
weapon case source CASE "a company register" "company 00000000" unavailable --at 2026-12-31 --by "an analyst"
weapon case text CASE a3                           # each line with the place to cite
weapon case state CASE decision "One mail with a deadline" --by "an analyst" --fact result=decided --supports a3#L1
weapon case review CASE d1 confirmed --by "a reviewer" --why "The mail says so"
weapon case show CASE                              # what it holds and what it still lacks
weapon case report CASE --language cs --keep --to out
```

`CASE` stands for the id that the first command prints. The same goes over HTTP, MCP and Rhai: every line but the last option
is one of the operations in [`federation.md`](federation.md).

## What a case holds

**An artifact** is a file as it came, kept under its SHA-256. The same file handed over twice under the same name and from the same source is one artifact. What weapon reads out of it is
another artifact, and that one names the run it came from. An original is never changed.

**A statement** has a kind, and the kind says which facts it needs and whether it has to cite a place. `a3` is an
artifact, `a3#L4-7` its lines four to seven and `a3#P2` a page. A place that is not there is refused.

<!-- derived:kinds -->
| Kind | First id | Has to cite | Has to say | May say |
| --- | --- | --- | --- | --- |
| `observation` | `o1` | yes |  | `at`, `valid_from`, `valid_to` |
| `event` | `t1` | yes | `at` | `source_id`, `actor`, `does`, `object`, `reach` |
| `entity` | `e1` | yes | `type` | `identifier`, `scheme`, `jurisdiction`, `owner`, `valid_from`, `valid_to` |
| `relation` | `r1` | yes | `from`, `to`, `relation`, `standing`, `basis` | `impact`, `valid_from`, `valid_to` |
| `claim` | `c1` | yes | `standing` | `at`, `valid_from`, `valid_to` |
| `hypothesis` | `h1` | no |  | `instead_of` |
| `requirement` | `q1` | no | `code` | `catalogue` |
| `assessment` | `s1` | no | `of`, `result` |  |
| `finding` | `f1` | yes |  | `about`, `impact` |
| `question` | `u1` | no |  | `ask` |
| `recommendation` | `n1` | no | `because` |  |
| `decision` | `d1` | yes | `result` |  |
| `action` | `m1` | no | `owner` | `because`, `due`, `measure`, `system`, `device`, `device_name`, `keeps`, `pid`, `started`, `sha256`, `before`, `touches` |
<!-- /derived -->

**A review** says who judged the statement and why. What was confirmed or rejected stays that way; a correction is a new statement
that names the old one. A relation that rests on a shared name, address, country or domain stays a candidate, because
strangers share those. A measure goes from its review over the authorization to being carried out and verified, and the
last two need a place that shows it.

**A run** says what a reader did and how it ended. A source that somebody asked, such as a register, is a run too: `weapon case source` keeps
who asked it for what and how it answered, also when it did not. weapon asks nobody here and did not see the answer, so an
outcome that is whole needs the artifact that holds it.

**An answer of a program or a joined server** goes into the case whole. `weapon case gather` runs a `call` or a `lookup` and keeps
the answer as an artifact, with the run, the input and the contract of the server that was in force. weapon cannot say
whether an answer is all there is, so such a run is `partial`. One that failed is kept as a run without an answer.

## Who did it

The names behind `--by` are what somebody typed. A `[[principal]]` of the configuration has a token of their own, and what comes with it is
noted under their `id` in the audit log and in the case, whatever name was typed: over HTTP as the bearer token, on the
command line and for `weapon mcp` in `WEAPON_TOKEN`. Each review says how it compares with the author of the statement:

| `eyes` | What it means |
| --- | --- |
| `two` | two persons, and both showed who they are |
| `same` | one person did both, or an agent of theirs did one of it |
| `unknown` | at least one of them did not show who they are |

`until` says when a right ends. From then on its token opens nothing, and a session that began with it starts nothing more. The right
of an agent ends with that of its person.

A token says who holds it. It gives nobody other rights than the local token does.

## From a case to somebody else

```sh
weapon case gather CASE lookup '{"tool":"whois","target":"example.com"}'
weapon case handle CASE verified --by "an analyst" --why "Before the export"
weapon case export CASE --by "an analyst" --why "The client asked for the evidence"
weapon case handle CASE handed_over --by "an analyst" --to "Example Ltd" --why "By hand"
weapon case witness CASE --signed receipt.txt      # with the signature in receipt.txt.sig
weapon case handle CASE receipt_confirmed --by "an analyst" --of k3 --why "The receipt is signed"
weapon case show CASE custody                      # the whole way of the material, with who entered each step
```

**The export** is a folder inside the case, and its path stands in the answer. It holds the journal, the originals, the
statements of the witnesses and a text that says how to verify it. The answer tells three things apart: that it was written, what each
witness said, and what a look at the folder came to. What `--leave-out a1=reason` leaves out is named there with the reason, and such an
export is never told as whole.

**A witness** has a key that weapon does not have, best on a machine that the operator of weapon does not control. It learns the id of the case, the
number of its lines and the hash of the last one, and nothing of what the case holds. `weapon-verify witness` is one: it remembers what it
signed, and refuses a case that became shorter or whose last line is another one. `weapon case show` says up to which line somebody
confirms the case. A witness that does not answer is told, and the export is written.

**The recipient** needs a reference that came another way than the folder: the hash of the last line, or the public keys of the witnesses.

```sh
cargo install --locked --path crates/weapon-verify
weapon-verify FOLDER --head HASH --signers FILE
```

It ends with 0 when all holds and is confirmed from outside, with 10 when something is broken and with 12 when it cannot tell.
Without a reference it cannot tell, because the parts of a folder that somebody made anew fit each other as well. The program is a crate of its own that
takes no code from the one that writes exports, and `README.txt` in the folder says how to do the same with `shasum` and
`ssh-keygen` alone. `weapon-verify statement FOLDER --by NAME` prints what a recipient signs to confirm the receipt.

## How a run ends

The exit code of a program is not enough: a register that did not answer and a register without a record can end alike. Only an
outcome that is whole may stand for "nothing is there", and several runs are whole together only when each of them is. The report says that of all the sources that were asked; one that was asked
the same again counts with its last answer.

<!-- derived:outcomes -->
| Outcome | Whole | What it says |
| --- | --- | --- |
| `found` | yes | finished with results |
| `nothing_found` | yes | finished, no matching record in the named scope |
| `partial` | no | a part of the result only |
| `unavailable` | no | the source did not answer |
| `denied` | no | the source refused access |
| `invalid_input` | no | the input was refused |
| `limit_exceeded` | no | a limit was exceeded |
| `cancelled` | no | cancelled |
| `contract_failed` | no | the answer could not be read |
| `dependency_missing` | no | a program it needs is not there |
| `not_verified_live` | no | nobody verified it on the live source |
<!-- /derived -->

## The services it can follow

A service is a file with its steps, its output and its limits. A case keeps the version it was opened with. It is at its end when no
step is left and the decision is confirmed, or when a confirmed decision says that the question cannot be
decided and the case names what is not known.

<!-- derived:services -->
| Service | The question | What the client gets | Limits |
| --- | --- | --- | --- |
| `company-before-signing` | Who is the other side, who acts for it, and what speaks against signing? | A dossier with the sources of every statement, contradictions and gaps | A register shows what was entered into it, not what is true. A shared name is no identity. |
| `own-exposure` | Which of the client's own things can be reached from the internet, and who answers for them? | An inventory with owners, findings and measures | It covers the inventory that was handed over. What is missing there is missing here. |
| `compliance-evidence` | Which requirements do the documents show to be met, and which not? | A table of requirements with documents, contradictions and gaps | A document shows what was written down, not that it is done. Whether the law is met is for a lawyer. |
| `reputation` | What is said in public about the client, where does it come from, and is it true? | A timeline of statements with their first source and an assessment | A copy of a text is no second source. A search never finds everything that was published. |
| `critical-supplier` | What stops when a supplier fails, and what replaces it? | A map of dependencies with impact, replacement and open tasks | A contract shows what was agreed, not that a replacement works. Only a test shows that. |
| `taken-over-account` | Was the account used by somebody else, since when, and is it the client's again? | A timeline, measures and the evidence that the account is restored | An account is not a person and not a device. What the export does not cover may have happened. |
| `suspected-leak` | Did data leave, or could they only have been read? | A conclusion that keeps reachable, opened and transferred apart, with other explanations | An opened file is no proof of a transfer. A missing record is no proof that nothing happened. |
| `extortion` | What exactly was sent, when and from where, and what goes to the police? | A package with the originals, a timeline and exact identifiers, for review | A sender can be forged. The package says what was received, not who wrote it. |
| `recovery` | What was restored, what was verified, and what was not? | A state of recovery with the parts that are not restored or not verified | A backup that nobody restored is not verified. An entry here restores nothing. |
| `before-marriage` | What debts, obligations and property does each of the two bring into the marriage, and what is not known? | One report for both, with the answer of every register for each of them, contradictions and gaps | A register shows what was entered into it. A loan between friends is in none of them. The review says nothing about character. |
<!-- /derived -->

Each service has one constructed case in [`scenarios`](../crates/weapon-cases/scenarios): the material, what is said about it, who
reviews it and how it has to end. A [test](../crates/weapon-core/tests/scenarios.rs) takes every one of them from the first document to
the report, in English and in Czech. Two of the ten end with the answer that the material does not allow a decision.

### The registers of a service

A service can name the registers and other sources it asks. `before-marriage` does, because its answer is only as good as
the sources behind it. The case then says for each register how many people it was asked about and what it answered,
and a register nobody asked keeps the case open. Silence counts as asked and is told as silence. The order follows from
what an answer brings: a date of birth, a number of a business, a file number.

weapon asks none of these registers. A person does, and writes the answer down with the operation `source`, by the name of the register or
its id. An answer of `criminal` is refused: the two show that extract to each other, and no case keeps it.

<!-- derived:registers -->
| Register | Who gets an answer | Shows | Does not show | Follows from |
| --- | --- | --- | --- | --- |
| `population` [Population register](https://portal.gov.cz/sluzby-vs/S1993) | only the person | Name, date of birth, address and marital status. The other registers are asked by these. | Anything about money or property. |  |
| `insolvency` [Insolvency register](https://isir.justice.cz/isir/common/index.do) | anyone | Insolvency proceedings begun since 2008, debt relief included, with their files. | Debtors struck off after the time set by law, and debts without a proceeding. | `population` |
| `enforcement` [Central register of enforcement](https://www.ceecr.cz/) | anyone | Enforcement by private bailiffs that is final and still runs. | Enforcement by courts, tax offices, municipalities and health insurers, and what ended more than 15 days ago. | `population` |
| `bank-credit` [Bank credit register (BRKI)](https://www.kolikmam.cz/) | only the person | Loans, cards and overdrafts at banks, with the way they are repaid. | Lenders who do not report there, and loans between people. |  |
| `other-credit` [Non-bank credit register (NRKI)](https://www.cncb.cz/) | only the person | Leasing, instalment sales and loans of the non-bank lenders that report there. | Lenders who do not report there. |  |
| `arrears` [SOLUS registers](https://www.solus.cz/rady/vypis-z-registru/) | only the person | Missed payments reported by its members. | Creditors who are not its members. |  |
| `accounts` Statements of the person's own accounts | only the person | Regular payments that no register explains, such as instalments to a private lender. | Cash, and an account that the person does not mention. | `bank-credit`, `other-credit`, `arrears` |
| `land` [Land register](https://www.cuzk.gov.cz/Katastr-nemovitosti/Poskytovani-udaju-z-KN/Poskytovani-udaju-z-KN.aspx) | only the person | Houses, flats and land in the whole country, with mortgages, easements and pending changes. | Their price, property abroad, and a cooperative flat, which is a share and not ownership. | `population` |
| `vehicles` [Register of road vehicles](https://portal.gov.cz/informace/udaje-z-registru-silnicnich-vozidel-na-portalu-obcana-INF-281) | only the person | Vehicles that the person owns or operates now. | Whether they are paid for. |  |
| `companies` [Commercial and other public registers](https://or.justice.cz/ias/ui/rejstrik) | anyone | Offices and shares in companies, associations and foundations, past ones too, and filed accounts. | A guarantee that the person gave for the company's debts. | `population` |
| `owners` [Register of beneficial owners](https://esm.justice.cz/) | only the person | Who a company belongs to in the end. | Everything from strangers: the register is closed to the public since 17 December 2025. | `companies` |
| `trades` [Trade licensing register](https://rzp.gov.cz/) | anyone | Trades, current and ended, with the identification number. | Income, and debts of the business. | `population` |
| `tax` [Tax office: state of the personal tax account](https://portal.gov.cz/sluzby-vs/S39071) | only the person | Arrears and overpayments of taxes. | A tax that will be assessed later. | `trades` |
| `insurance` [Social security and health insurer](https://www.cssz.cz/) | only the person | Arrears of insurance, which is mostly a matter of the self-employed. | Periods that nobody has checked yet. | `trades` |
| `vat` [Register of VAT payers](https://adisspr.mfcr.cz/) | anyone | Whether the tax office calls the business unreliable. | The reason, and the amount. | `companies`, `trades` |
| `pledges` [Register of pledges](https://www.nkcr.cz/sluzby/overovani-a-vypisy-z-rejstriku/vyhledavani-v-rejstricich-a-kontaktni-misto-czech-point) | anyone | Pledges that notaries entered, for instance on a business or on things. | Mortgages on land, which are in the land register. | `population`, `companies` |
| `regimes` [List of documents on matrimonial property](https://portal.gov.cz/sluzby-vs/S8614) | anyone | Whether a contract or a judgment changed the property regime, for instance in an earlier marriage. | The text of the contract, and contracts that were not entered. | `population` |
| `declaration` Written statement of each of the two | only the person | What no register holds: loans between people, guarantees, maintenance. | What the person leaves out. It is set against all the other answers. | `accounts` |
| `courts` [Court proceedings (infoSoud)](https://infosoud.gov.cz/) | anyone | How far a known case has come. | Cases whose file number nobody gave us. | `insolvency`, `enforcement`, `declaration` |
| `criminal` [Criminal records](https://portal.gov.cz/sluzby-vs/S8893) | shown to each other | Convictions that are not expunged. The two show the extract to each other, if they want to. | It never comes to us: the law lets few people process data on convictions, and the case refuses it. |  |
<!-- /derived -->

## What weapon reads

`mail` splits a message into headers, text and attachments. `table` reads CSV with a line of names. The readers of audit exports stand in
[`exports.toml`](../crates/weapon-cases/exports.toml), with the name of each, its form and the address of its
description. weapon reads these files itself and asks no service. A line that it
could not read makes the run partial, and the answer says how many there were. With `events` the earliest events found also
become statements on the timeline.

### A PDF, a Word document, a web page or a picture

These are read by a program on your machine. weapon hands it the bytes and takes the text; the program gets no path to a file,
except for the images and recordings below, and no argument of yours, can write nothing into a file, and is stopped after 60 seconds or 16 MiB. Why, and what this does not bound, stands in
[ADR 0021](adr/0021-a-document-is-read-by-a-program-that-gets-no-path.md).

<!-- derived:documents -->
| Reader | Program | How it is called |
| --- | --- | --- |
| `metadata` | [exiftool](https://exiftool.org/exiftool_pod.html) | `exiftool -config '' -json -G1 --System:all -` |
| `pdf` | [pdftotext](https://poppler.freedesktop.org/) | `pdftotext -layout -enc UTF-8 - -` |
| `ocr` | [tesseract](https://tesseract-ocr.github.io/tessdoc/) | `tesseract stdin stdout -l eng` |
| `ocr_czech` | [tesseract](https://tesseract-ocr.github.io/tessdoc/) | `tesseract stdin stdout -l ces+eng` |
| `docx` | [pandoc](https://pandoc.org/MANUAL.html) | `pandoc +RTS -M512M -RTS --sandbox -f docx -t plain --wrap=none` |
| `odt` | [pandoc](https://pandoc.org/MANUAL.html) | `pandoc +RTS -M512M -RTS --sandbox -f odt -t plain --wrap=none` |
| `html` | [pandoc](https://pandoc.org/MANUAL.html) | `pandoc +RTS -M512M -RTS --sandbox -f html -t plain --wrap=none` |
| `image` | [ewfverify](https://github.com/libyal/libewf) | `ewfverify -q -d sha256 image.E01` |
| `recording` | [capinfos](https://www.wireshark.org/docs/man-pages/capinfos.html) | `capinfos -M -A recording` |
| `copy` | [ewfexport](https://github.com/libyal/libewf) | `ewfexport -q -u -f raw -t - image.E01` |
<!-- /derived -->

```sh
weapon case read CASE a4 pdf                       # the text, page by page: cite it as a5#P2
weapon case read CASE a4 metadata                  # what the file says of itself
weapon providers                                   # which of the programs are installed here
```

- When a program or the language data of Tesseract are not installed, the run ends with `dependency_missing`.
  `weapon providers` looks for the programs only, not for the language data. Install all with
  `brew install exiftool poppler tesseract tesseract-lang pandoc`, or with
  `apt-get install libimage-exiftool-perl poppler-utils tesseract-ocr tesseract-ocr-ces pandoc`.
- A page of a PDF without text may be a scan, so the answer is partial and says which pages these
  are, up to twenty, or that no text was found at all. Export the page as a PNG,
  JPEG or TIFF, hand that over and read it with `ocr` or `ocr_czech`.
- A recognised text can be wrong. Compare it with the picture before you cite it.
- Metadata say what somebody or some program wrote into the file. They are no proof of origin or time.
- The run keeps the version of the program and its whole command line, so somebody else can repeat the call. It does
  not keep which language data Tesseract used, and other data can give another text.
- `lookups` in the configuration bounds how many programs each process of weapon runs at once, those of `weapon lookup`
  included. With `0` none runs, and these readers are refused.

### An image of a disk or a packet recording

weapon makes no image and records no traffic. It takes over what somebody made, lets a proven program check it, and makes a working copy.

```sh
weapon case take CASE disk.E01 --kind physical_image --source "the client" --by "an analyst" \
    --range "sectors 0 to 8191" --read-errors none --write-protection "a write blocker" \
    --reference HASH --reference-from "the signed protocol"
weapon case read CASE a2 image                     # is the image whole, and does it agree with that hash
weapon case copy CASE a2 --by "an analyst" --why "To look for a mail"
weapon case take CASE traffic.pcapng --kind live_collection --source "the client" --by "an analyst" \
    --range "the interface of the mail server" --consistency "recorded while the server worked"
weapon case read CASE a5 recording                 # its period, its packets, and what it lost
```

Files come from one folder, which `intake` in the configuration names; without it nothing is taken over. A caller gives the plain name of a file there. A
path, a link and a folder are refused, and so is a folder inside the tree that weapon examines. One acquisition has 1 TiB at most and leaves 1 GiB of the disk free.
Images in the format of EnCase come in parts, `.E01`, `.E02` and so on. Name the first, and weapon takes the others along. A part that is missing is named, and
then the image is neither verified nor copied.

**How it came to be is the word of a person.** weapon does not read it out of the file, because a program writes there what it was told. What somebody has to say
depends on the kind, and "not known" is an answer too. What nobody said stands in the record and in the report as such.

<!-- derived:acquisitions -->
| Kind | What it is | Has to say | What it cannot show |
| --- | --- | --- | --- |
| `physical_image` | image of a whole medium | `range`, `read_errors`, `write_protection` | It holds what the medium gave when it was read. What stood in an unreadable sector is not in it, and an encrypted medium stays encrypted. |
| `logical_export` | export of chosen data | `range`, `consistency` | It holds what was chosen. Deleted files, free space and what the program that exported left out are not in it. |
| `snapshot` | snapshot | `range`, `consistency` | It holds what the system had written by then. What was only in memory is not in it, and a database in it may be unfinished. |
| `live_collection` | collected from a running system | `range`, `consistency` | The system went on and the collection itself changed it. Its parts come from different moments, and nobody can repeat it. |
| `handed_over` | handed over, made by somebody else |  | Nobody in this case saw how it was made. What is told about that is the word of the one who handed it over. |
<!-- /derived -->

From the moment in `vouched_from` weapon vouches that the bytes are the same. It says nothing of the time before.

- **Verified** means that `ewfverify` read the image to its end and found the hash that is stored in it. Whoever changes an image can store a new hash, so the
  answer says that the image only agrees with itself, unless `--reference` gives a hash that came another way. The outcome is taken from
  what the program printed: whole, damaged with its sectors, cut short, no image, or not known. Its exit code is the same for most of them.
- **A working copy** of an image is its content, written by `ewfexport`. It gets a name only when its hash is the one that was verified. If the
  program is stopped or fails, nothing is left of it. Every other file is copied as it is. The copy lies in the folder named after the audit log with `.copies` behind it, and the
  case says that it was made. weapon does not delete it: `weapon case forget` names the copies that are still there.
- **A recording** is counted by `capinfos`. Losses are known only when the recording tells them, as pcapng can; otherwise the answer says so. Packets that were
  cut to a length make it partial.
- These programs get a copy in a folder of its own and never the file of the case. An image may take twelve hours and a recording one. The disk needs room for the
  image twice and for its content.
- Install them with `brew install libewf wireshark`, or with `apt-get install ewf-tools wireshark-common`.
- Other forms of images, such as a raw copy or AFF4, are kept and copied as files. Of a raw copy `--reference` compares a SHA-256 at once. An encrypted
  medium stays encrypted: weapon has no way to open one.

## A measure on a device

An action can be one that weapon sends to the system that manages the devices of the client: cut a device off, connect it again, or end one
process. The first such system is Microsoft Defender for Endpoint. It was tested against a simulated system only, so try it first on a device that you set aside for it.

```sh
weapon case state CASE action "Cut desk-1 off" --by "an analyst" --fact "owner=the client" --fact measure=isolate \
    --fact system=edr --fact device=ID --fact device_name=desk-1.example.com --fact keeps=management_only \
    --fact before=collected_first --fact "touches=open connections"
weapon case review CASE m1 reviewed --by "an analyst" --why "The id is from the console of the system"
WEAPON_TOKEN=$TOKEN_OF_CLIENT weapon case review CASE m1 authorized --by "the client" --why "It sends data out"
WEAPON_TOKEN=$TOKEN_OF_ANALYST weapon case measure CASE m1 --device desk-1.example.com --by "an analyst" --why "Agreed by phone"
weapon case measure-state CASE o1        # ask until it says confirmed; `answer` names the artifact, here a2
WEAPON_TOKEN=$TOKEN_OF_ANALYST weapon case review CASE m1 performed --by "an analyst" --why "The system confirms it" --supports a2
```

`ID` is the id of the device in Defender, forty digits of 0-9 and a-f. Both persons are a `[[principal]]` of the kind `person`, and `edr` is the
`name` of a `[[manager]]` that allows `isolate`.

- **Two persons** take part, each with a token of their own: one authorizes, another one starts. A script, a flow and an assistant can propose a
  measure and can neither authorize, start nor close one. Whoever holds a person's token counts as that person.
- **A permission holds 24 hours**, and no longer than the `due` of the action. After that, propose the action again.
- **Before it is sent**, weapon compares the id and the name of the device with the system. It refuses while the system still works on another measure for it, and while the same is open in another case.
- **The order is written into the case first.** So a lost answer leaves a trace: the order is then `not_known`, and the same is not sent again until the system says that
  it failed or does not list it. If the system itself gave up waiting, the order stays `not_known`: look at the device.
- **A person closes an order** of which the system says nothing more. They look at the device, add what shows its state to the case and review the action
  as `performed` or `cancelled` with that place in `--supports`. A new action can then be authorized.
- **As long as nobody knows what came of an order**, the case cannot be deleted. While any case of the folder cannot be read, no measure is
  sent, and the refusal names that case. Look at its folder and move it away from the others if it is damaged.

| State of an order | What it says | Sent again |
| --- | --- | --- |
| `not_known` | no answer that settles it; it may have happened | no |
| `accepted` | the system took it over, and nothing is confirmed | no |
| `confirmed` | the system says that it was done | no |
| `failed` | the system refused it, was not reached, or says that it failed or was cancelled | yes |
| `absent` | at least ten minutes after it was sent, the complete list of the system does not hold it | yes |

- **What the system says of a measure** is kept as an artifact; of a refusal only its code is noted. A person cites it when they say that the action was performed. Check by another way whether the device is really cut off.
- **A process** is its number, the time of its start to the millisecond with its zone, and the SHA-256 of its program in lower case, because Windows gives the
  number of an ended process to a new one. An administrator uploads
  `scripts/defender/weapon-end-process.ps1` into the library of the system. It compares all three on the device and ends that one process or none.
  Live response has to be on there, and the script either signed by the client or unsigned scripts allowed.
- **`[[manager]]`** in `weapon.example.toml` names the system and the measures that the client agreed to. Without it nothing is ever sent.

[ADR 0028](adr/0028-a-measure-is-sent-once-and-by-a-second-person.md) has the reasons.

## Where it lies and who can read it

The folder is named after the audit log with `.cases` behind it, so without a setting it is `.weapon/audit.jsonl.cases`. Only your account may enter it.
Every case has a folder of its own there, with a journal and the originals. Each line of the journal holds the hash of the
one before.

- Who has no `[[principal]]` stays nameless: the name of a reviewer is then only what the caller wrote.
- Whoever has the local token, or your account, reads every case. Clients that must be kept apart get a configuration each,
  with an audit log of its own.
- The files are not encrypted by weapon.
- The audit log holds the id of a case, the hashes of what was added and which program read which artifact, and no
  text of a client.
- Known forms of secrets, such as keys, tokens and a password behind its name, are replaced in every answer and report. The original
  keeps them, and so does an export, which holds the journal and the originals as they are. A form that weapon does not know stays, so read a report before you hand it over.
- `keep_days` says when a client wants the case deleted. weapon shows that it is due and deletes nothing by itself.
  `weapon case forget` deletes the folder; a backup may still hold it.

## In the browser

The view **Cases** of `/console` works on the cases of the server it comes from. It lists them with what each still lacks, and shows one in parts:

- **Overview**: the steps of its service, done or missing, and what else is open.
- **Statements**: each with its facts, its places, its reviews and what corrects it. A new one is written in a form that asks for the
  facts of its kind only, and a review offers only the states that may follow. An authorized measure is sent from here, and its orders stand under it.
- **Timeline** and **Relations**: the events in their order, and the entities as a graph. A line in it is solid when a source
  states the relation, dashed when it was derived, and dotted when it is only a candidate.
- **Material**: what was handed over and what was made of it. A file is chosen or a text written; a request takes only a small file, and a
  larger file goes in with `weapon case add`, or from the intake folder with the form for images and recordings. A working copy is made here too. A citation opens at its line, and each line shows the statements that cite it.
- **Runs and sources**: how each ended, and what all sources say together.
- **Custody and export**: what happened to the material, who entered it and who showed a token, and up to which line somebody outside has
  confirmed the case. From here a handover is written down, a witness is asked, what a recipient signed is brought in, and the case is
  exported. The answer tells the witnesses, the export and its check apart.
- **Report**: as it reads now, to download with its manifest or to keep in the case.

The address names the case, the part and the place, so a link leads to the same line. Every change is asked for twice.
The page is a client of the operations above: it can do nothing that they refuse. The public site has no such view, because it holds no case.

## What it does not judge

It does not say whether a document is genuine, a statement true or a review careful. The chain of the journal shows a change
only to someone who noted its last hash elsewhere, for example from a report, or who has the key of a witness. No witness knows what happened
before the first line, or what nobody entered. A token and a key say who holds them, and a stolen one speaks for its owner.
