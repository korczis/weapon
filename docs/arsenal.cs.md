<!-- of: 5b979649 -->
# Arzenál: programy, které weapon spouští na tomto stroji

*[English](arsenal.md)*

`weapon scan` se obrací na skener, který běží jako server ([`federation.md`](federation.cs.md)). `weapon arsenal`
spouští program nainstalovaný přímo tady, třeba nmap, a průběžně hlásí, co dělá.

```sh
weapon arsenal tools                       # tabulka níže
weapon arsenal run whois example.com       # pasivní program
weapon arsenal local jq filter=.name input=people.json   # místní program
weapon arsenal local git-log repo=some/clone              # další
weapon arsenal local ffmpeg-probe input=film.mov          # a ještě jeden
```

Aktivní program, tedy takový, který posílá pakety na cíl, od vás nejdřív potřebuje dvě věci: režim elevated
a zakázku, která říká, s čím klient souhlasil. Zkopírujte příklad ze svého klonu a zapište do něj adresy, porty,
rychlost, nejdelší dobu a konec:

```sh
cp engagement.example.toml engagement.toml
```

Uveďte ho ve `weapon.toml` ve stejné složce a režim tam zapněte (`WEAPON_ELEVATED=1` to udělá pro jeden
shell):

```toml
engagement = "engagement.toml"

[modes]
elevated = true
```

Pak se zeptejte, co je povolené a co by nmap udělal. Plán potřebuje nainstalovaný nmap a nic neodešle:

```sh
export WEAPON_CONFIG="$PWD/weapon.toml"
weapon engagement
weapon arsenal run nmap 192.0.2.0/28 --ports 80,443 --rate 100 --seconds 60 --plan
```

Aktivní program je zároveň skener, a to pro všechno, co weapon se skenery dělá: viz
[nmap jako skener](#nmap-jako-skener).

S `--plan` se běh posoudí a vypíše se jeho příkaz. Bez této volby se program spustí a každá událost je
jeden objekt JSON na řádku: `started`, `finding`, `line`, `unanswered` s počtem portů bez odpovědi, pokud
nějaké jsou, a na konci `exited` nebo `failed`. weapon programy neinstaluje. Hledá je v `PATH`, a když
některý chybí, je to chyba, i s `--plan`.

## Programy

<!-- derived:arsenal-cs -->
| Program | Druh | Co řekne | Příkaz |
| --- | --- | --- | --- |
| `whois` | pasivní | Kdo si zaregistroval doménu nebo adresu, podle registru | `whois TARGET` |
| `dig` | pasivní | Adresy jména od nastaveného jmenného serveru | `dig +noall +comments +answer -q NAME` |
| `subfinder` | pasivní | Subdomény, které znají veřejné zdroje | `subfinder -silent -duc -d NAME` |
| `gau` | pasivní | Adresy stránek, které znají webové archivy | `gau NAME` |
| `dnstwist` | pasivní | Registrované domény, které vypadají podobně jako dané jméno | `dnstwist --registered --format csv NAME` |
| `nmap` | aktivní | Otevřené porty TCP tak, že se na ně připojí | `nmap -sT -n -Pn --disable-arp-ping -p PORTS --max-rate RATE -oX - NETWORKS` |
| `jq` | místní | Co filtr udělá z JSON, každá hodnota na svém řádku | `jq -c --unbuffered -L . [-r] [-R] [-s] [-n] [-S] [-e] -- FILTER < INPUT` |
| `git-log` | místní | Commity repozitáře, každý na svém řádku: otisk, čas, autor a předmět | `git --no-lazy-fetch -C REPO log --format=%H%x09%cI%x09%an%x09%s --no-show-signature --fixed-strings --max-count COUNT --author AUTHOR --grep MESSAGE [--first-parent] --end-of-options AT ^WITHOUT -- PATH` |
| `git-show` | místní | Jeden commit se zprávou a změněnými soubory, nebo jeden soubor, jak tehdy vypadal | `git --no-lazy-fetch -C REPO show --pretty=fuller --date=iso-strict --no-show-signature --no-notes --no-mailmap --diff-merges=dense-combined --no-ext-diff --no-textconv --no-color --submodule=short -O/dev/null --numstat [-p] --end-of-options WHAT -- PATH` |
| `git-diff` | místní | Co se změnilo mezi dvěma commity, s počtem přidaných a odebraných řádků v každém souboru | `git --no-lazy-fetch -C REPO diff --no-ext-diff --no-textconv --no-color --submodule=short -O/dev/null --numstat [-p] --end-of-options ^FROM TO -- PATH` |
| `git-files` | místní | Soubory commitu, každý na svém řádku: práva, typ, otisk a cesta | `git --no-lazy-fetch -C REPO ls-tree -r --end-of-options AT PATH` |
| `git-blame` | místní | Každý řádek souboru s commitem, autorem a časem, ze kterých pochází | `git --no-lazy-fetch -C REPO blame --no-textconv --date=iso-strict AT -- FILE` |
| `git-refs` | místní | Větve, značky a další odkazy repozitáře, každý na svém řádku: otisk, typ a jméno | `git --no-lazy-fetch -C REPO for-each-ref --format=%(objectname)%09%(objecttype)%09%(refname) --end-of-options UNDER` |
| `ffmpeg-probe` | místní | Co je ve filmu nebo nahrávce, jako JSON: formát, délka, obraz a zvuk | `ffprobe -hide_banner -loglevel warning -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -show_format -show_streams -of json=compact=1 -i fd: < INPUT` |
| `ffmpeg-convert` | místní | Film jako MP4, které přehraje skoro cokoli (H.264 a AAC), na přání menší | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -map 0:V:0 -map 0:a:0? -vf scale=-2:2*trunc(min(ih\,HEIGHT)/2) -c:v libx264 -pix_fmt yuv420p -crf QUALITY -c:a aac -threads 2 -f mp4 fd: > OUTPUT` |
| `ffmpeg-cut` | místní | Část filmu nebo nahrávky tak, jak je, beze ztráty, ve formátu Matroska | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -ss FROM -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -t LENGTH -map 0:V? -map 0:a? -c copy -f matroska fd: > OUTPUT` |
| `ffmpeg-audio` | místní | Samotná první zvuková stopa, jako AAC v souboru M4A | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -map 0:a:0 -c:a aac -f mp4 fd: > OUTPUT` |
| `ffmpeg-picture` | místní | Jeden snímek z filmu, jako PNG | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -ss AT -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -map 0:V:0 -vf scale=-2:2*trunc(min(ih\,HEIGHT)/2) -frames:v 1 -c:v png -f image2pipe fd: > OUTPUT` |
<!-- /derived -->

Tabulka se odvozuje z `TOOLS` v souboru
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs), zapisuje ji `just docs` a zastaralou odmítne test.

- **Pasivní** programy se ptají registrů, webových archivů nebo jmenného serveru a ti se dozvědí, na co.
  Ve dvou případech může otázka dojít i k cíli: jmenný server na tomto stroji, který překládá sám, se ptá
  jmenných serverů cíle, a `whois` jde za odkazem registru na server se záznamem, který může provozovat
  držitel adres. To druhé plyne z toho, jak whois funguje; nezkoušelo se to.
- **Aktivní** programy posílají pakety na cíl.
- **Místní** programy nemají cíl a nic neposílají. Pracují s tím, co jim dáte, a to jen z příkazového řádku:
  viz [jq nad tím, co mu dáte](#jq-nad-tím-co-mu-dáte),
  [git nad repozitářem, kterému nevěříte](#git-nad-repozitářem-kterému-nevěříte) a
  [ffmpeg nad filmem, kterému nevěříte](#ffmpeg-nad-filmem-kterému-nevěříte).

## Co běh potřebuje

| Kontrola | Pasivní | Aktivní | Místní |
| --- | --- | --- | --- |
| `modes.orchestrate` je zapnutý | ano | ano | ano |
| `modes.elevated` je zapnutý, protože program má stupeň `high` | ne | ano | ne |
| Porty, rychlost a doba jsou zadané a spolu s adresami leží v rozsahu zakázky | ne | ano | ne |
| Začátek lze zapsat do auditního logu | ano | ano | ano |

Zakázka je soubor, který určuje `weapon.toml`, tentýž, podle kterého se řídí `weapon scan`
([`engagement.example.toml`](../engagement.example.toml)). Žádná volba příkazu `arsenal` neukáže na jiný.

- **Adresy.** Aktivní program bere adresy IPv4, ne jména: zakázka uvádí adresy, a kam vede jméno,
  rozhoduje jeho držitel. Zadat lze až 256 adres, sítí a rozsahů oddělených čárkou,
  `192.0.2.4,192.0.2.6`. Každá adresa se skenuje jednou a jediná mimo zakázku znamená odmítnutí celého
  seznamu. Vyloučené adresy se odečtou dřív, než je program uvidí; je-li některá položka seznamu, tak jak
  byla napsaná, vyloučená celá, odmítne se celý seznam. URL aktivní program nebere: zeptal by se jen
  hostitele, ať by v ní stálo cokoli dalšího.
- **Porty.** Jen TCP. `U:53,80` znamená pro nmap jiné porty než pro zakázku, proto se odmítne.
- **Rychlost.** weapon ji předá programu a sám nic nepočítá. nmap jí omezuje své sondy. Sonda je spojení
  TCP a jádro opakuje SYN toho, na které nikdo neodpoví; o těchto paketech `--max-rate` neví. Po síti jich
  tedy jde víc, než říká rychlost, nejvíc k mlčícím portům.
- **Jeden běh naráz.** Každý běh smí využít celou rychlost, takže druhý aktivní program v téže zakázce
  se odmítá, dokud první neskončí a jeho program není mrtvý. Pořadí patří souboru zakázky, i když ho
  uvádějí dvě konfigurace, a nezmění se, když se soubor přesune, odkáže na něj odkaz nebo se na jeho místě
  zapíše znovu. Když se během běhu, nebo dokud žije program běhu, který přišel o své hlídače, soubor
  přesune a zároveň zapíše znovu, je to nová zakázka s vlastním pořadím. Kopii souboru, jiného uživatele
  počítače ani sken jiným skenerem, třeba masscanem, tohle pořadí nezdrží, takže dohromady mohou rychlost
  překročit. Zámky leží v `/tmp/weapon-UID`.
- **Doba.** Běh skončí na svém limitu podle hodin stroje, nebo podle doby, po kterou běžel, podle toho, co
  nastane dřív. Notebook, který se uspal, tedy neskenuje dál. Obojí se čte pětkrát za sekundu. Běh nesmí
  přesáhnout platnost zakázky a na to se weapon ptá znovu při startu.
- **Log.** `arsenal.run` obsahuje příkaz s úplnou cestou k programu a značku zakázky, `arsenal.end` to, jak
  běh skončil (návratový kód nebo slovo jako `stopped`, ne text události), a v `of` řádek, ke kterému patří,
  a `refused` to, co se odmítlo a proč.

## Co program dostane

Program nečte jen svůj příkaz: `NMAP_ARGS` v prostředí přidá nmapu cíle a volby a totéž umí konfigurační
soubor. Proto se spouští

- s `PATH` bez relativních položek, s `LANG`, `LC_*` a `TMPDIR` a bez jakékoli další vaší proměnné
  (`/bin/sh`, který program zdrží, dokud nesmí začít, přidá `PWD`, `SHLVL` a `_`);
- s prázdnou složkou místo domovské, konfigurační i pracovní; po běhu se smaže.

Místní program dostane méně: žádnou proměnnou a žádnou domovskou složku.

**Vaše konfigurace ani klíče k API se nepoužijí**, a to ani u pasivních programů: subfinder a gau se ptají
jen zdrojů, které klíč nechtějí. Proxy nastavená v prostředí se také nepoužije.

weapon vezme první program toho jména v absolutní složce z `PATH`. Odmítne ten, který běží jako jiný
uživatel (setuid nebo setgid), protože by ho nedokázal zastavit. Co je program zač, neověřuje. nmap najde
domovskou složku účtu i bez `HOME` a může číst své tabulky jmen v `~/.nmap`; ty pojmenovávají porty ve
výstupu. Soubor, který byl v shellu otevřený bez close-on-exec, zůstane otevřený i programu, stejně jako
u každého jiného příkazu.

## jq nad tím, co mu dáte

```sh
weapon arsenal local jq filter=.name input=people.json
cat people.json | weapon arsenal local jq 'filter=.age > 17' exit-status=true
```

Každá hodnota se píše jako `NAME=VALUE`. Bez `input` si weapon vezme vlastní stdin:

<!-- derived:jq-cs -->
| Hodnota | Nutná | Co to je |
| --- | --- | --- |
| `raw-output` | ne | Text vypsat bez uvozovek a zpětných lomítek |
| `raw-input` | ne | Brát každý řádek vstupu jako text, ne jako JSON |
| `slurp` | ne | Brát celý vstup jako jeden seznam |
| `null-input` | ne | Spustit filtr jednou, nad `null`; vstup v něm čte `inputs` |
| `sort-keys` | ne | Seřadit klíče každého objektu |
| `exit-status` | ne | Říct návratovým kódem, zda je poslední hodnota false, null nebo chybí |
| `filter` | ano | Co udělat s každou hodnotou JSON, v jazyce jq |
| `input` | ne | Soubor, který se má číst; bez něj to, co přijde na stdin |
<!-- /derived -->

Každý výsledek jq je událost `line`, jakmile je na světě, i když vstup ještě přichází.

- **Vstup.** weapon soubor otevře a předá jeho obsah. Cestu se jq nedozví a složka se odmítne. Stejně tak
  terminál na stdin, kde byste vy čekali na jq a jq na vás; `</dev/null` mu nedá nic.
- **Filtr** je jeden řádek, nejvýš 4 096 bajtů. Ten, který začíná na `-`, se odmítne, takže pište `(-1)`. Odmítne se
  i ten, který začíná slovem `import`, `include` nebo `module`, protože umí přečíst kterýkoli váš soubor. `env` je
  ve filtru prázdné.
- **Konec.** Běh se zastaví po 60 sekundách, s `--seconds` i dřív, a po 16 MiB výstupu. Paměť omezená není.
- **Návratový kód** je ten od jq a `means` v události `exited` říká, co znamená: 0 skončil sám, 2 nerozuměl
  svému příkazu, 3 filtr není platný, 5 vstup není JSON nebo na něm filtr selhal. S `exit-status` znamená `1`, že
  poslední hodnota je false nebo null, a `4`, že žádná nebyla. Filtr si může zvolit vlastní kód pomocí `halt_error`.
  Když běh zastavil weapon, je kód 1 a událost je `failed`.
- **Log** obsahuje filtr a seznam procesů ho ukáže i jiným uživatelům tohoto stroje. Heslo do něj nepatří.

Je potřeba jq 1.7 nebo novější; starší příkaz odmítne. Přes HTTP, MCP ani Rhai se místního programu nikdo nezeptá.
Proč, a co z jq tu chybí, říká [ADR 0027](adr/0027-a-local-program-runs-from-the-command-line-only.md).

## git nad repozitářem, kterému nevěříte

```sh
weapon arsenal local git-log repo=some/clone count=20
weapon arsenal local git-diff repo=some/clone from=v1.0 to=main patch=true
weapon arsenal local git-show repo=some/clone what=HEAD:README.md
```

Repozitář, který vám někdo poslal, je vstup jako každý jiný, jenže git od něj bere příkazy: jeho konfigurace a atributy
mohou jmenovat programy a obyčejný `git log` jeden z nich spustí, aby ověřil podpis. Těchto šest čtení nic nespustí,
nic nestáhne a nic nezmění.

<!-- derived:git-cs -->
| Program | Hodnota | Nutná | Co to je |
| --- | --- | --- | --- |
| všechny | `repo` | ne | Složka repozitáře nebo složka v něm; bez ní ta, ve které jste |
| `git-log` | `count` | ne | Nejvýš kolik commitů; bez něj 100 |
| `git-log` | `author` | ne | Jen commity s tímto textem ve jménu nebo adrese autora |
| `git-log` | `message` | ne | Jen commity s tímto textem ve zprávě |
| `git-log` | `first-parent` | ne | U sloučení jít jen po prvním rodiči |
| `git-log` | `at` | ne | Commit, od kterého se začne: otisk, větev, značka nebo `HEAD~2`; bez něj `HEAD` |
| `git-log` | `without` | ne | Vynechat, co už obsahuje tento commit, třeba `main` |
| `git-log` | `path` | ne | Jen tento soubor nebo složka, jak je zná repozitář; lze zadat víckrát |
| `git-show` | `patch` | ne | Ukázat i změněné řádky, nejen kolik jich v kterém souboru je |
| `git-show` | `what` | ne | Commit nebo značka, nebo soubor v commitu jako `HEAD:README.md`; bez něj `HEAD` |
| `git-show` | `path` | ne | Jen tento soubor nebo složka, jak je zná repozitář; lze zadat víckrát |
| `git-diff` | `patch` | ne | Ukázat i změněné řádky, nejen kolik jich v kterém souboru je |
| `git-diff` | `from` | ano | Commit, se kterým se porovnává, zpravidla ten starší |
| `git-diff` | `to` | ne | Commit, který se porovnává; bez něj `HEAD` |
| `git-diff` | `path` | ne | Jen tento soubor nebo složka, jak je zná repozitář; lze zadat víckrát |
| `git-files` | `at` | ne | Commit, jehož soubory se vypíšou; bez něj `HEAD` |
| `git-files` | `path` | ne | Jen tento soubor nebo složka, jak je zná repozitář; lze zadat víckrát |
| `git-blame` | `at` | ne | Commit, ve kterém se soubor čte; bez něj `HEAD` |
| `git-blame` | `file` | ano | Soubor, jak ho zná repozitář |
| `git-refs` | `under` | ne | Jen to, co je pod tímto jménem, třeba `refs/tags`; lze zadat víckrát |
<!-- /derived -->

- **Co je zavřené.** Programy na podpisy, porovnávání, převody a slučování, stránkovač, hooky, hlídač souborů
  a každá cesta ke vzdálenému repozitáři. Nečte se ani vaše vlastní konfigurace gitu. Co částečnému klonu chybí, to
  chybět zůstane.
- **Co tu není.** `status`, `ls-files` a porovnání s pracovní složkou nebo indexem. Nad pracovní složkou git spouští
  filtry repozitáře a žádný přepínač tomu nezabrání, a už samo čtení rozděleného indexu změní čas jeho souboru. O změnách,
  které nejsou v commitu, se tu proto nic nedozvíte.
- **Hodnoty.** Revize jmenuje jeden commit: `main..side`, `^main` a `:file` se odmítnou. Co už obsahuje `main`,
  vynecháte pomocí `without=main`. Cesta, autor i zpráva jsou texty, ne vzory.
- **Co zůstává otevřené.** Repozitář může mít objekty, pracovní složku nebo část konfigurace v jiné složce, tak jako
  připojená pracovní složka. git tam jde a čte vaším jménem; přepínač proti tomu nemá. Repozitář vám tedy může ukázat
  jiný váš repozitář. Než výstup předáte dál, podívejte se do něj.
- **Konec** je stejný jako u jq: 60 sekund a 16 MiB.
- **Návratový kód** je ten od gitu: 0 skončil sám, 128 vzdal to, protože tohle není repozitář, patří jinému uživateli
  nebo v něm není, co se po něm chtělo, 129 nerozuměl svému příkazu.

Je potřeba git 2.45 nebo novější; starší skončí s kódem 129 dřív, než se na repozitář podívá. Který přepínač co z toho
zavírá, říká [ADR 0028](adr/0028-git-only-reads-and-trusts-no-repository.md).

## ffmpeg nad filmem, kterému nevěříte

```sh
weapon arsenal local ffmpeg-probe input=film.mov
weapon arsenal local ffmpeg-convert input=film.mov output=small.mp4 height=720 --seconds 900
weapon arsenal local ffmpeg-cut input=film.mov output=part.mkv from=90 length=30
```

Za filmem se může skrývat seznam: jmenuje další soubory nebo adresy, ffmpeg je otevře a co v nich najde, vloží do nového
filmu. Řídí se obsahem, takže se seznam může jmenovat `film.mp4`. Těchto pět úloh otevře jen ten soubor, který uvedete,
a nic jiného.

<!-- derived:ffmpeg-cs -->
| Program | Hodnota | Nutná | Co to je |
| --- | --- | --- | --- |
| všechny | `input` | ne | Film nebo nahrávka; bez něj soubor, ze kterého jde stdin, nikdy roura |
| `ffmpeg-convert` | `height` | ne | Nejvýš kolik řádků pixelů má obraz, který se nikdy nezvětší; bez nich 2160 |
| `ffmpeg-convert` | `quality` | ne | Kolik se ztratí: 16 málo a velký soubor, 40 hodně; bez ní 23 |
| `ffmpeg-convert` | `output` | ano | Nový soubor s koncovkou `.mp4`; existující se odmítne |
| `ffmpeg-cut` | `from` | ne | Sekunda, kde část začíná; film začne klíčovým snímkem před tím. Bez ní od začátku |
| `ffmpeg-cut` | `length` | ano | Kolik má část sekund |
| `ffmpeg-cut` | `output` | ano | Nový soubor s koncovkou `.mkv`; existující se odmítne |
| `ffmpeg-audio` | `output` | ano | Nový soubor s koncovkou `.m4a`; existující se odmítne |
| `ffmpeg-picture` | `at` | ne | Sekunda filmu, ze které snímek je; bez ní první snímek |
| `ffmpeg-picture` | `height` | ne | Nejvýš kolik řádků pixelů má obraz, který se nikdy nezvětší; bez nich 2160 |
| `ffmpeg-picture` | `output` | ano | Nový soubor s koncovkou `.png`; existující se odmítne |
<!-- /derived -->

- **Co vznikne.** `ffmpeg-convert` udělá H.264 a AAC v MP4, `ffmpeg-cut` beze ztráty zkopíruje, co v souboru je, do
  formátu Matroska, `ffmpeg-audio` udělá M4A a `ffmpeg-picture` PNG. Název, místo, kapitoly a titulky filmu se vynechají.
  `ffmpeg-probe` vypíše svůj JSON jako události `line`.
- **Film** musí být soubor, protože ffmpeg v něm skáče tam a zpátky. Roura se odmítne. Může to být MP4, MOV, Matroska,
  WebM, AVI, MPEG-TS, Ogg, MP3, FLAC, WAV nebo AAC. Playlist se odmítne, i když je neškodný.
- **Nový soubor** zakládá weapon a existující nikdy nepřepíše. Když běh selže nebo se zastaví, weapon ho smaže, pokud
  sám nebyl ukončen násilně.
- **Co je zavřené.** Síť, každý další soubor, zařízení, vlastní filtry, hlášení do souboru a každá proměnná vašeho
  prostředí.
- **Konec.** Úloha, která dělá soubor, se zastaví po minutě nebo po době, kterou určíte pomocí `--seconds`, nejvýš po hodině,
  a také když soubor přeroste 4 GiB. Dvě vlákna dekódují a dvě kódují. Paměť omezená není.
- **Návratový kód** je ten od ffmpegu a `means` ho vysvětlí. 0 neříká, že byl film celý: co ffmpeg z poškozeného
  nepřečetl, to chybí a dozvíte se to jen z jeho chybového výstupu.

Je potřeba ffmpeg 6.0 nebo novější; starší skončí dřív, než film začne číst. `ffmpeg-convert` potřebuje takový, který je
sestavený s x264. Který přepínač co z toho zavírá, říká [ADR 0029](adr/0029-ffmpeg-opens-the-one-file-it-is-handed.md).

## Kdo ho zastaví

`weapon arsenal run` i `weapon arsenal local` jsou vždy dva procesy. Ten, který spustíte, jen předává výstup. Spustí weapon znovu jako
hlídače, který běh posoudí, vlastní skupinu procesů programu a tu skupinu ukončí,

- když vyprší čas, i když výstup nikdo nečte,
- když program skončí, protože jeho potomci mohou běžet dál,
- když skončí první proces nebo dostane HUP, INT, QUIT, USR1, USR2, PIPE nebo TERM. Zavře se s ním socket
  mezi oběma, takže to platí i pro SIGKILL.

Pozastavení prvního procesu klávesami Ctrl-Z nebo signálem SIGSTOP pro hlídače nic nemění: limit platí.
První proces zaskakuje za hlídače: když někdo hlídače ukončí nebo hlídač do tří sekund neodpoví na signál, první
proces ukončí jeho i program. Program začne až poté, co první proces zná jeho skupinu, takže to platí od
první chvíle. Prázdná domovská složka po ukončeném hlídači zůstane v dočasné složce.

Konec se hlásí naposled a v logu je ještě předtím. Pomalý čtenář ho dostane taky, i s veškerým výstupem
programu, který program stihl zapsat. Jen po signálu dá weapon čtenáři jednu sekundu a pak odejde; co do té
doby nepřečetl, je ztracené a konec je v logu.

**Co unikne:**

- Proces, který si založí vlastní relaci (`setsid`), skupinu opustí. Nic ho nezastaví. Jestli to některý
  z programů výše dělá, se nezkoumalo.
- Když někdo ukončí oba procesy weaponu signálem SIGKILL ve stejnou chvíli, třeba pomocí
  `killall -KILL weapon`, program běží dál.
- Hlídač zastavený signálem SIGSTOP nepočítá čas. Ctrl-C běh ukončí i tak.
- Program, který se weaponu nepodařilo ukončit, je jmenovaný v konci běhu.
- Když někdo hlídače ukončí přesně ve chvíli, kdy běh končí, může mít log pro něj dva konce, což `weapon audit` řekne, a skupina se
  může ukončovat dvakrát. Druhé ukončení by mohlo zasáhnout novou skupinu s týmž číslem, ale jen téhož
  uživatele.

## Kdy je sken celý

Návratový kód 0 u nmapu nestačí: weapon chce i prvek `finished` s `exit="success"`, který nmap píše
naposled. Když chybí, když se některý prvek nepodařilo přečíst nebo když nmap ohlásí méně adres, než dostal,
je návratový kód `arsenal run` 1 a úloha selhala. To, co chybí, by se jinak četlo jako „nic se nenašlo“.
Událost `exited` a záznam `arsenal.end` v auditním logu říkají jen, jak skončil program; log pak dostane
ještě další záznam, `arsenal.cut`.

Port ve stavu `filtered` sám nic neodpověděl. To není totéž co zavřený: stroj může být pryč, nebo pakety
něco cestou zahazuje. weapon takové porty spočítá a řekne které, jako nález `no-answer` s porty a rozsahy
portů jednoho hostitele, `1-21,23-60/tcp`. Od verze 7.92 nmap uvádí, které to jsou, i když jich hlásí mnoho
najednou. Se starší verzí takový sken celý není a weapon to řekne i s verzí, kterou potřebuje.

Pod rootem se nmap v místní síti ptá strojů přes ARP i s `-Pn` a mlčící vynechá. `--disable-arp-ping` to
vypíná, takže se každá adresa zkouší na každém portu.

Většina testů spouští weapon se skriptem shellu místo nmapu. Mluví jako záznam skutečného běhu,
`crates/weapon-arsenal/tests/nmap.xml`. `just neighbours` pustí proti tomuto stroji skutečný nmap a odmítne
výstup, ve kterém chybí prvek nebo atribut, jaký weapon v běžném skenu čte; vypíše i ty, které v záznamu
nejsou.

## nmap jako skener

Server `local:nmap` je součástí weaponu. S položkou níže se nmapu ptáte stejně jako masscanu: `weapon scan
nmap`, `jobs`, `events`, `records`, `compare` a `stop`, tytéž operace přes HTTP, MCP a Rhai a na příkazové
řádce `weapon react` ([`federation.md`](federation.cs.md)).

```toml
[[federation]]
name = "nmap"
url = "local:nmap"
allow = ["nmap_scan_start", "nmap_jobs_cancel"]
```

Pod ni patří řádky ze souboru [`federation/nmap.toml`](../federation/nmap.toml) jako `[federation.scan]`.

Sken je samostatná úloha. weapon spustí sám sebe jako jejího správce ve vlastní relaci a správce spustí
hlídače. Úloha proto pokračuje, i když skončí server nebo terminál, který o ni požádal, dokud nevyprší její
čas nebo ji někdo nezastaví. Brána ji posuzuje čtyřikrát: pro plán, pro start, ve správci a v hlídači. Správce
odmítne, když jeho konfigurace není ta, kterou má proces, který o sken požádal, ať už rozdíl dělá soubor,
proměnná nebo volba. Hlídač se ptá na totéž.

- **Kde.** Každá úloha je složka v `<name of the audit log>.jobs/` vedle auditního logu, čitelná jen pro vás: kdo
  si co vyžádal, každá událost a konec. Zůstanou, dokud je nesmažete. S `keep_jobs_days` v konfiguraci smaže
  start skenu nmapem jako úlohy, nebo start flow, ty úlohy obou, které skončily dřív, a log dostane pro
  každou `jobs.forget`. Úloha, z níž ještě může něco běžet, zůstane, ať je jakkoli stará. Klíč vrátí tutéž
  úlohu jen tak dlouho, dokud tu ta úloha je.
- **Stavy.** `running`, `succeeded`, `failed`, `cancelled` a `lost`. Úloha, které chybějí události, selhala,
  ať nmap řekl cokoli: četly by se jako „nic se nenašlo“. Ztracená úloha už nemá správce a nezanechala konec.
  Když někdo ukončil i hlídače příkazem `kill -9`, nikdo už její program nedrží v limitu. Dokud ten program
  žije, další běh se odmítá a `weapon stop` se ztracenou úlohou ho ukončí.
- **Zastavení.** `weapon stop` čeká na konec tři sekundy a pak řekne stav. V logu je `arsenal.stop`, a když
  program ukončilo samo zastavení, i `arsenal.end` se skupinou procesů. Zastavení ukončí i program, který tu
  zůstal po úloze, jež selhala. Když skupina existuje a její záznam je pryč, zastavení neukončí nic: skupinu
  pojmenuje a rozhodnete vy.
- **Velikost.** Úloha uchová 64 MiB událostí. Ta, která jich má víc, se zastaví a selhala.
- **Čím se liší od masscanu.** Nemá `offline`, protože nmap neumí skenovat bez vysílání. Úloha neuvádí
  zavřené porty ani bannery, takže `compare` seskupuje hostitele podle portů. `unanswered` v odpovědi úlohy
  počítá porty bez odpovědi: nikdo neví, jestli jsou otevřené. Když je takový port ve druhém skenu otevřený,
  `compare` ho uvede pod `unanswered`, ne mezi otevřenými ani zavřenými. Průběh v procentech tu není.
- **Rychlost.** Druhá úloha nmapu se odmítá, dokud jedna běží. Úloha masscanu vedle ní ne: dohromady mohou
  vysílat dvojnásobkem rychlosti ze zakázky.

Plán počítá sám weapon: nmapu se neptá, co by udělal. Posuzuje se příkaz, který nmap dostane.

## Jak je to postavené

- `weapon-arsenal` rozhoduje. `clear` vydá `Cleared`, který nejde jinde sestavit ani zkopírovat; drží
  `Permit` z `weapon-core`, jehož rozhodnutí je dokázané na modelu v
  [`Egress.lean`](../lean/Weapon/Egress.lean). Tento crate nic nespouští.
- `weapon-flow` spouští. `server.rs` odpovídá jako skener, `keep.rs` se stará o úlohu, `store.rs` je její
  složka. `guard` bere `Cleared` a nic jiného a spotřebuje ho; `follow` je proces před ním. Hlídač se spouští
  se stejnými argumenty a posuzuje je sám, takže ani ruční spuštění zakázku neobejde.

## Dotaz přes HTTP, MCP a Rhai

`lookup` se zeptá jednoho pasivního programu na jeden cíl a počká na odpověď: `weapon lookup whois example.com`,
`POST /lookup`, nástroj MCP `weapon_lookup` a `operate("lookup", …)` ve skriptu. Aktivní program se tu
odmítá; nmap se používá jako skener v rozsahu zakázky. Odmítá se i místní.

- Potřebuje `orchestrate` a přes HTTP i místní token. Běh se posuzuje a loguje jako u
  `weapon arsenal run`, i s tím, kdo se ptal.
- Cíl je název hostitele nebo adresa. URL se odmítne, protože může obsahovat heslo.
- Žádnou další volbu programu zadat nejde.
- `dig` hlásí úspěch, i když jmenný server selže nebo odmítne. weapon proto čte stav, který `dig` vypíše:
  neexistující jméno je odpověď, u serveru, který selhal, stojí důvod v `cut`.
- Po 60 sekundách nebo 1 MiB se program zastaví a `cut` v odpovědi řekne, proč není celá. Zastaví se i tehdy,
  když volající odejde nebo někdo ukončí weapon. Když ho zastavil weapon, stojí důvod v logu jako
  `arsenal.cut`, pokud někdo neukončil sám weapon.
- Když se weapon nedokáže spustit znovu, třeba proto, že někdo právě rozbil konfiguraci, dozví se volající
  jen to. Důvod je na chybovém výstupu weaponu, protože může obsahovat část konfigurace.
- `lookups` ve `weapon.toml` říká, kolik programů každý proces weaponu spustí naráz, bez nastavení 4 programy. Počítají
  se i ty, které čtou dokumenty do případu. Nula zavře obojí.
- Koho se program zeptá, ať je to registr, jmenný server nebo archiv, ten se dozví cíl i vaši adresu. weapon
  to nemůže vzít zpět a zakázka se k tomu nežádá.
- Odpověď napsal někdo třetí. Berte ji jako data, i když ji čte agent.

Proč jsou otevřené jen tyto programy, vysvětluje [ADR 0017](adr/0017-a-caller-may-ask-passive-programs.md).

## Co tu není

- **naabu.** Bylo tu a zmizelo. Do svých voleb přidává konfigurační soubor z domovské složky uživatele, i když
  `-config` ukazuje na jiný, takže odtud přicházely další porty, hostitelé i příkaz ke spuštění. A vysílá
  v dávkách: při rychlosti 20 otevřelo 39 spojení za sekundu.
- **httpx, nuclei, katana, nikto.** Jejich limity počítají požadavky, ne pakety, nebo otevírají spojení na
  porty a hostitele, které nikdo nezadal. Zakázka je dnes omezit neumí.
- **Názvy hostitelů v zakázce**, které webové nástroje potřebují.
- **masscan** jako místní program: `weapon scan` ho používá přes jeho server.
- **amass** 5 pracuje přes samostatný proces, který by weapon nedokázal zastavit.
- Všechno, co [ADR 0002](adr/0002-composable-streaming-box-engine.md) uvádí jako plánované.
