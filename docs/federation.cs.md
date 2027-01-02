<!-- of: f9eaa0ca -->
# Jak k weaponu připojit další nástroj

*[English](federation.md)*

weapon řídí jiné programy. Každý zůstává vlastním procesem nebo vlastním modulem, s vlastní licencí
a vlastními pravidly. Připojit ho je věc konfigurace, weapon se kvůli tomu znovu nesestavuje. Důvody jsou v ADR
[0003](adr/0003-one-federation-path.md).

Příkazy níže potřebují vaši konfiguraci: `export WEAPON_CONFIG="$PWD/weapon.toml"`.

## Server s nástroji

Položka `[[federation]]` ve `weapon.toml` určuje server MCP: buď adresou `url`, nebo příkazem `command`, který
[ho spustí](#server-který-je-program). Položka s obojím nebo bez obojího se odmítne. Z adres se podporuje jen
`http://`; k jinému stroji se dostanete tunelem. `token_env` je jméno proměnné, ve které je token
serveru, nikdy ne token sám. `url` se jménem uživatele nebo heslem se odmítne už při čtení
konfigurace, protože volající adresu vidí. `timeout_seconds` (60) ukončí volání, na které nepřichází odpověď.

```toml
[[federation]]
name = "waveglass"
url = "http://127.0.0.1:8073/mcp"
allow = ["tune"]
effects = { spectrum = "read", tune = "change" }
```

Každý nástroj čeká, dokud ho neschválíte v té podobě, jakou má. Přečtěte si, co server nabízí, a řádky, se kterými
souhlasíte, vložte na konec jeho položky, nad její případné další tabulky:

```bash
weapon tools waveglass --approve
```

```toml
[[federation]]
name = "waveglass"
url = "http://127.0.0.1:8073/mcp"
# a ostatní řádky položky tak, jak byly

[federation.approved]
# waits, read: The band as power over frequency
# {"declared":{"readOnlyHint":true},"inputSchema":{…},"outputSchema":null}
"spectrum" = "1f0c…"
```

```bash
weapon call waveglass spectrum '{"points":128}'
```

Nad každým řádkem stojí kontrakt, který řádek schvaluje. Řádek nedostane nástroj, jehož kontrakt je delší než zhruba
24 KiB nebo jehož jméno obsahuje znaky, které nejsou vidět. Otisk zahrnuje nástroj tak, jak ho server popisuje, s popisem i schématy, jeho účinek a to, kdo ho zveřejňuje.
U serveru, který je programem, nezahrnuje příkaz. Nástroj, který se změní, má rozhodnutí `changed` a je zase zavřený,
stejně jako nový, který má `waits`. Tabulka schválení je v položce jen jedna: další řádky do ní přidejte bez nadpisu
a řádek nástroje, který se změnil, nahraďte.

Existují dvě širší nastavení. `contract`, který `weapon tools` také ukáže, schvaluje všechny nástroje serveru tak, jak jsou, a server s jakýmkoli
jiným seznamem se pak nepoužije. S `new_tools = "run"` běží podle svého účinku i nástroj, který nikde uvedený není:
nastavte to jen u serveru, jehož příští nástroj byste schválili bez čtení. Ani jedno neotevře nástroj, který
má v `approved` jiný otisk. Sken potřebuje schválené nástroje, které plánují, spouštějí, ruší a vypisují úlohy.
Sledování úlohy a čtení jejích záznamů potřebují schválené i nástroje, které k tomu slouží. Samo zrušení úlohy na schválení nikdy nečeká,
pokud je nástroj v `allow` a volání jmenuje úlohu a nic jiného. Schválení nezapisuje žádná
operace; důvody jsou v [ADR 0026](adr/0026-a-joined-tool-waits-until-it-is-approved.md).

**Když nástroj hledáte** mezi mnoha, nejdřív vyhledejte a pak čtěte jen to, co potřebujete:

```bash
weapon find-tools spectrum
weapon read-tools waveglass/spectrum
```

`find_tools` ukazuje, co se smí volat, ke každému nástroji jeden řádek; `--all` přidá i ty, které se volat nesmějí.
`read_tools` vrátí celý kontrakt nejvýš pěti nástrojů. Odpovědi obou operací nepřesáhnou při jakémkoli počtu nástrojů
zhruba 24 KiB a kontrakty se o to místo dělí: ten, který se nevejde, přijde bez textů a s údajem o délce. Na takový
nástroj se zeptejte samostatně. Přes HTTP, MCP a Rhai chodí `tools` po stejně dlouhých stránkách, příkaz vypíše
všechny najednou. Agent tak může pracovat s velkým serverem, aniž by četl celý jeho katalog. Popis, který server
k nástroji píše, jsou jen data a weapon se jím neřídí. Z toho, co server říká, bere v úvahu jen nápovědy o účinku.

Server může být i součástí samotného weaponu. Jeho položka má místo adresy `url = "local:<name>"`
se jménem, pod kterým ho program drží (`Locals` v
[`transport.rs`](../crates/weapon-core/src/transport.rs)). Jméno, které weapon nezná, je chyba
při prvním dotazu. Dnes zná `local:nmap` ([`arsenal.md`](arsenal.cs.md#nmap-jako-skener)) a `local:flow`
([`flows.md`](flows.cs.md)). Všechno ostatní v položce zůstává a funguje stejně: `allow`, `effects`, `contract`,
`sources` i tabulka skenu. Každá kontrola popsaná níže proběhne dřív, než se dotaz dostane k serveru, ať k němu vede
jakákoli cesta. Jen `token_env` tam nemá význam a její nástroje schválení nepotřebují, protože jsou součástí weaponu.

Kdo smí schválený nástroj zavolat, záleží na tom, co nástroj dělá.

| Účinek | Jak se pozná z příznaků serveru | Kdy běží |
| --- | --- | --- |
| `emit` | `openWorldHint` je true, ať `readOnlyHint` říká cokoli | jen jako sken, viz níže, nebo jako dotaz, který jste uvedli v `passive` |
| `read` | jinak když `readOnlyHint` je true | vždy, když jsou zapnuté `introspect` a `orchestrate` |
| `change` | jinak když `openWorldHint` je false | s oběma režimy zapnutými, když je nástroj v `allow` |
| `emit` | cokoli jiného, i mlčení | jen jako sken, viz níže |

[`Tools.lean`](../lean/Weapon/Tools.lean) dokazuje, že nástroj, který o sobě říká, že sahá ven, neotevře
žádný příznak ani žádné vaše slovo v `allow` nebo `effects`.

**Dotaz** se ptá veřejného zdroje, třeba rejstříku firem. Žádná zakázka ho pokrýt nemůže, protože rejstřík
není ničí cíl. Každý takový nástroj uveďte v `passive`:

```toml
[[federation]]
name = "prismatic"
url = "http://127.0.0.1:4014/api/mcp/jsonrpc"
passive = ["osint.czech-ares"]
```

- Běží jen tehdy, když o něm i jeho server říká, že čte (`readOnlyHint`), neříká, že ničí, a `effects` ho
  neoznačuje za nic horšího než `read`. Spuštění skeneru zůstává zavřené, i když ho uvedete.
- Jeho účinek zůstává `emit` v každém seznamu i formuláři, protože se otázku a vaši adresu dozví třetí strana.
- Na co jste se ptali, stojí v auditním logu tak, jak to je. Myslete na to, než se zeptáte na člověka.
- Obsluha ve `weapon react` ho nevolá, ani s `--live`: nález skenu by opustil tento stroj, aniž se na něj
  někdo podíval.
- weapon tu oběma příznakům věří. Než nástroj uvedete, přečtěte si, co dělá, a nastavte `contract`, aby se
  nepoužil server, který své nástroje změnil.

Důvody jsou v [ADR 0020](adr/0020-a-joined-lookup-is-named.md).

`effects` mluví za server, který mlčí. U serveru, který nemlčí, může účinek jen zpřísnit. Nástroj,
jehož jméno má některý skener jako svůj `start`, je vždy `emit`, a to na každém serveru v konfiguraci
a bez ohledu na to, co říká ten server nebo `effects`.

Server může na volání odpovědět v rozporu s MCP, bez `content` i bez `structuredContent`. weapon pak předá
jeho výsledek tak, jak přišel.

Nástroje, kterými weapon čte skener, tedy ty uvedené v `[federation.scan.events]`, v její části `jobs` a v
`[federation.scan.records]`, musí mít účinek `read`. Nástroji, který ho nemá, `allow` nepomůže.

## Server, který je program

Mnoho serverů MCP žádnou adresu nemá. Spouští je příkaz a mluví přes svůj standardní vstup a
výstup. Taková položka má místo `url` pole `command`:

```toml
[[federation]]
name = "notes"
command = ["notes-server", "--read-only"]
folder = "notes"
pass_env = ["PATH", "HOME"]
secret_env = ["NOTES_TOKEN"]
```

- `command`: program a za ním jeho argumenty, každý přesně tak, jak je napsaný. Žádný shell je nečte, takže `~`,
  `$HOME` ani `*` tam nic neznamenají. Program zapsaný s `/` se hledá od složky konfiguračního souboru, každý jiný
  v absolutních složkách z `PATH`. Jméno, které `PATH` najde ve složce, kterou weapon zkoumá, se odmítne, i když
  tam vede přes odkaz: pokud ho opravdu chcete, napište celou cestu. Program, který běží jako jiný uživatel
  (setuid), se odmítne.
- `folder`: kde se program spustí. Relativní cesta se počítá od složky konfiguračního souboru a ta platí
  i tehdy, když žádnou neuvedete. Leží-li tato složka ve stromu, který weapon zkoumá, uveďte ji: jinak se nic
  nespustí, protože spouštěče jako `npx` berou programy ze složky, ve které začínají.
- `pass_env`: jména proměnných, které program dostane, třeba `PATH` a `HOME`. Jiné nedostane. Z `PATH`
  dostane absolutní složky bez těch, které leží ve složce, kterou weapon zkoumá. Jméno, které není nastavené, je
  chyba.
- `secret_env`: jména proměnných s tajemstvím tohoto programu. weapon je nepředá ničemu
  jinému, co spouští: receptům, skriptům, příkazům shellu ani jiným serverům.

Dvě položky nemohou sdílet jedno tajemství. `pass_env` odmítne jméno, které obsahuje TOKEN, SECRET, PASSWORD, KEY nebo
CREDENTIAL. V žádném z obou seznamů nesmí být `WEAPON_LOCAL_TOKEN`, `WEAPON_EXEC_TOKEN` ani `token_env` z konfigurace.
Nepište tajemství mezi argumenty: argumenty běžícího programu si přečte každý uživatel počítače. Co
weapon říká bez tokenu, třeba `/summary`, prozradí, že server je program, ale ne který, kde
ani s jakými proměnnými. V logu je program, počet jeho argumentů, jeho složka a jména
proměnných. Když program skončí, jeho poslední slova jdou na chybový výstup weaponu a hodnoty ze `secret_env` se
z nich odstraní, a to v podobě, v jaké jsou, i v podobě, jakou mají v textu JSON; jiná podoba, třeba Base64, se
nepozná. Když už weapon sám program nepotřeboval a celá jeho skupina je pryč, není to varování a ukáže to jen
`RUST_LOG=weapon_core=debug`.

**Co je stejné jako u serveru s adresou.** Účinky, `allow`, `contract` i zakázku posuzuje
týž kód, dřív než se dotaz dostane k programu. Nástroj, o kterém server mlčí, je zavřený. Položka
může být i skener.

**Co stejné není.** Všichni sdílejí jeden proces i to, co si pamatuje, takže dotaz může čekat za dotazem
někoho jiného. Položka nemůže být krokem [flow](flows.cs.md): její úlohy by nedokázal zastavit nikdo kromě samotného
flow. Program a každý argument, který je souborem, zůstává v seznamu schopností jako každý jiný a `invoke` ho odmítne,
takže ho nikdo nespustí mimo tyto kontroly. Soubor pojmenovaný uvnitř argumentu, jako v `--script=x.sh`, vidět není.

**Kdo ho spouští.** Program vybíráte vy, ve svém konfiguračním souboru a nikde jinde: žádný požadavek, skript ani
stránka ho nemůže přidat, změnit ani vybrat. Položka je vypínač a otevírá jen tento jeden program. Dotaz na něj
potřebuje `orchestrate` a u operací i `introspect`; přes HTTP potřebuje také místní token. `exec`
potřeba není, protože volající žádný příkaz nevybírá. Kdo se tedy smí serveru ptát, může způsobit jeho spuštění,
i agent připojený přes MCP. Výpis schopností, `weapon summary` ani čtení konfigurace nic
nespouštějí; spouští až první dotaz.

**V logu.** Než program začne běžet, stojí tam `remote.start`. Když se ten řádek nedá zapsat, nic se
nespustí. `remote.end` obsahuje důvod konce, i když se program vůbec nepodařilo spustit. Spuštění, které
weapon zamítne, zanechá `refused`. Kdo se ptal, se pak dozví jen to, že program nejde spustit: cesta,
složka a jméno proměnné jdou do logu a na chybový výstup weaponu.

**Čas.** Spuštění i odpověď mají každé svých `timeout_seconds`. Volající, který odejde dřív, třeba stránka, která
sleduje úlohu, ukončí jen vlastní čekání: spouštění pokračuje a další volající ho najde. Dotaz, kterému vyprší
čas, se vezme zpět, pokud ho program ještě nepřečetl. Jinak se programu řekne, že už nikdo
nečeká. V obou případech se ho weapon pomocí `ping` zeptá, jestli žije, a dokud program říká aspoň něco, zůstává
kvůli ostatním a jejich úlohám. Program, který zavře svůj vstup, zatímco v něm leží nepřečtený dotaz, odhalí také
až tento `ping`, takže ten jeden dotaz čeká celý svůj čas.

**Co ho ukončí.** weapon ukončí skupinu procesů programu, který

- po takovém `ping` nic neřekne po dobu `timeout_seconds`. Dotaz položený předtím, než ta doba uplynula, má
  pořád svůj vlastní čas; pozdější dotaz tuto dobu neprodlouží;
- po dobu `timeout_seconds` nepřijme nic z toho, co se mu říká;
- do té doby neodpoví na pozdrav;
- pošle řádek delší než 16 MiB, nebo během minuty víc než 10 000 řádků nebo 16 MiB, které nikomu neodpovídají;
- přišel o malý proces, který nad ním dohlíží.

Program skončí i tehdy, když skončí weapon: po jednom příkazu, když se zavře vstup `weapon mcp` (hned, nebo
po pěti sekundách, pokud je ještě otevřené nějaké volání), a když weapon ukončí signál
(`SIGTERM`, `SIGINT`); weapon na něj přitom čeká, nejvýš několik sekund. Když někdo weapon zabije
(`SIGKILL`) nebo se zavře jeho terminál (`SIGHUP`), ukončí skupinu onen druhý proces. Programu, který skupinu
opustil, si pak nikdo nevšimne a v logu chybí jeho `remote.end`. Program,
který uvázl, a ten, který už není potřeba, weapon nejdřív požádá, aby skončil, a dá mu dvě sekundy; ostatní zabije
hned. Na jeden program čeká nejvýš 8 MiB dotazů.

Další dotaz ho spustí znovu, nejvýš pětkrát za 10 minut. Potom chyba řekne, ať se podíváte, co řekl
naposledy; to stojí na chybovém výstupu samotného weaponu. Rozpracovaný dotaz se neopakuje, protože už
mohl být proveden. Text, který není JSON, odpovědi, o které nikdo nežádal, a oznámení se zahazují. `remote.end`
v logu říká, proč program skončil, a v `group_gone`, zda s ním skončila celá jeho skupina; co skupinu opustilo dřív,
vidět není. Když ze skupiny něco zbude, weapon vedle ní druhý program nespustí a řádek uvádí číslo
`group`, abyste ji mohli ukončit.
Příkaz jako `weapon call` si spustí vlastní program a ukončí ho spolu se sebou, i s každou úlohou, která
v něm běží.

**Co chce server po weaponu** (`sampling/createMessage`, `roots/list`, `elicitation/create` a cokoli
jiného), to se odmítne s chybou -32601. Log jmenuje každý z těch tří jednou za každé spuštění a všechny ostatní
jednou dohromady. Odpověď dostane jen `ping`.

**Před čím to nechrání.** Program běží pod vaším účtem a má vaše soubory, i soubor s tokenem weaponu, a vaši
síť. Může také číst proměnné, se kterými byl spuštěn sám weapon, i jeho tokeny, protože
systém je ukazuje každému programu téhož uživatele. weapon omezuje to, oč program žádá, ne to, co
program dělá. Připojte jen takový, který byste
spustili i ručně. Co program spustí jako jiný uživatel, třeba přes `sudo`, je mimo dosah a běží dál. Stejně tak
to, co skupinu procesů opustí záměrně, pomocí `setsid`. Důvody jsou v ADR
[0015](adr/0015-a-joined-server-may-be-a-program.md). Potřebuje to unixový systém.

[`federation/prismatic.toml`](../federation/prismatic.toml) obsahuje takovou položku pro prismatic. Jeho serveru
MCP jsme se zeptali ručně 31. prosince 2026. [Co odpověděl](../crates/weapon/tests/recorded/prismatic.json), je
zaznamenané a test se na to ptá z příkazové řádky, přes HTTP, přes MCP i ze skriptu. Český rejstřík za ním ten den
většinou vracel chyby 502 a 504. V 19:48:29 UTC odpověděl: na číslo 00006947 jedním záznamem, Ministerstvem financí.
V 21:07:16 přišel tentýž záznam i přes `weapon call prismatic osint.czech-ares`.
Je to jedno číslo z jednoho rejstříku v jeden den a o ostatních zdrojích prismatic nic neříká.

Dotaz přes prismatic odpoví hned, nebo vrátí `"status": "running"` a `run_id`. S tímto id se ptejte
`osint.run.get`, dokud se stav nezmění. `failed` s důvodem v `reason` znamená, že se zdroj nepřečetl. Neznamená,
že v něm nic není.

## Skener

Server, který skenuje, dostane navíc `[federation.scan]`. Řádky pro masscan jsou v
[`federation/masscan.toml`](../federation/masscan.toml) a ve `weapon.example.toml`, řádky
pro nmap v [`federation/nmap.toml`](../federation/nmap.toml), pro flow ve
[`federation/flow.toml`](../federation/flow.toml).

- `plan`, `start`, `cancel`: jména nástrojů. weapon skenuje, jen když je v `allow` nástroj `start`, a
  `weapon stop` funguje, jen když je tam `cancel`. Úloha, která není tím, co bylo v plánu, se zruší bez
  ptaní.
- `sources` (přímo v `[[federation]]`): složky s vlastními programy skeneru. weapon vypíše, co
  v nich najde, a nespouští to, takže `invoke` nespustí skener mimo zakázku.
  Relativní cesta začíná ve složce konfiguračního souboru a složka, která neexistuje, je
  chyba. Uveďte každou kopii skeneru pod `root`: spolu s tou, kterou jste uvedli, se zavře jen kopie se stejným
  id. Váš skript, který skener spouští, se nezavře.
- `[federation.scan.arguments]`: jak tento skener nazývá cíle, porty, rychlost a
  další části skenu. Nástroj, který skeny spouští, musí přijímat cíle,
  porty, rychlost, dobu a klíč, výjimky, pokud nějaké jsou, a `offline` pro
  sken offline; jinak se nic nespustí. `label` je nepovinný: dostane klíč ještě jednou, pro
  skener, který ho ukazuje ve svém seznamu úloh.
- `[federation.scan.events]`: který nástroj hlásí události úlohy a kde v jeho odpovědi stojí. Její
  `kinds`, `state`, `reason`, `partial` a `progress` říkají, co z události ukáže stránka; každé lze
  vynechat a stránka pak tu část neukáže. Stránka odpovědi, která hlásí události, musí posunout kurzor;
  když to neudělá, je to chyba, protože by se tytéž události hlásily znovu.
- `[federation.scan.events.jobs]`: který nástroj vypisuje úlohy, které stavy znamenají, že je úloha
  otevřená, a kde úloha uvádí svůj `label`. Potřebují to `weapon jobs` a `weapon stop` a také
  `weapon react`, aby sledoval všechny úlohy; bez toho mu jednu určí `--job`. `weapon scan` to potřebuje, aby našel
  úlohu, jejíž odpověď se ztratila. `next` vede k textu, kterým se žádá o další stránku, nebo k null za
  poslední. Seznam, který neříká ani jedno, nebo který dvakrát uvede tutéž stránku, je chyba.
- `[federation.scan.records]`: které nástroje vydají úlohu a její záznamy a kde má záznam
  adresu, port a banner. Uvádí také stavy, které znamenají otevřený a zavřený port, a u skeneru, který je
  hlásí, i stavy portů bez odpovědi (`unanswered`, s `ports` pro místo jejich
  seznamu), služby, které
  posílají stále stejný text (`steady`), a protokoly, které říkají jen to, že stroj běží, a
  hostitele proto nespojují (`presence`). Tabulka, které některá z těchto částí chybí, se odmítne a chyba ji
  pojmenuje, kromě `unanswered` a `ports`: skener bez nich o takových portech nic neříká, což nikdy neznamená,
  že všechny odpověděly.
  Potřebují ji `weapon compare`, `weapon records` a každé sledování.
- `[federation.scan.answer]`: kde v plánu stojí rozsahy, porty, rychlost, `transmits`, otisk
  a odmítnutí, jako ukazatele JSON. `steps` je pro skener, který práci předává jiným, jako to dělá
  flow: místo seznamu, který u každého z nich uvádí `scanner`, `ports` a `rate`, a také `share`, když je `rate` jen nejvyšší rychlost,
  kterou dostane.

Sken potřebuje zakázku: zkopírujte [`engagement.example.toml`](../engagement.example.toml), napište do ní,
s čím klient souhlasil, uveďte soubor ve `weapon.toml` a do `allow` dejte nástroj, který spouští, i ten, který
ruší: `allow = ["masscan_scan_start", "masscan_jobs_cancel"]`. `weapon engagement` řekne, co je
povolené a do kdy, nebo proč povolené není nic. Každá operace potřebuje `orchestrate`. Všechny kromě
`library`, `lookup` a `correlate` odpovídají něčím o sousedovi nebo o zakázce, takže potřebují i `introspect`, a to na
každém rozhraní: plán jmenuje adresy, které zakázka vynechává, a odmítnuté `call` jmenuje
servery. Když se zeptáte na knihovnu, která tu není, vyjmenuje `library` ty z konfigurace jen se
zapnutým `introspect`. Oba režimy potřebuje i sledování a `weapon react`.

`tools` zanechá svůj řádek v auditním logu dřív, než se zeptá serveru, a volání dřív, než se nástroj zavolá.

```bash
weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}' --plan
```

S `--plan` skener jen řekne, co by udělal. K jeho rozsahům, portům a rychlosti přidá weapon
`seconds`, nejdelší dobu, po kterou smí sken trvat, a `exclude`, adresy, které vynechává zakázka a
požadavek. Bez této volby sken proběhne, v tomto pořadí:

1. Akce se posoudí podle zakázky: adresy, porty, rychlost, doba, konec.
2. Skener plánuje. Adresy, porty a rychlost z plánu se porovnají s povolením a s
   `offline` musí plán říkat, že se nic nevysílá.
3. weapon se podívá, jestli volající ještě čeká. Když klient MCP požadavek zrušil, klient HTTP
   zavěsil nebo někdo zastavil skript, nic se nespustí a log to řekne. Potom se do auditního logu zapíše
   záměr. Když to selže, nic se nespustí.
4. Sken se spustí, jednou. Když se odpověď ztratí, je chybou nebo nejmenuje úlohu, příkaz ke spuštění se
   znovu neposílá. weapon hledá úlohu podle jejího štítku: jednou, když chybou odpověděl sám nástroj,
   jinak nejvýš třikrát. Po 10 sekundách se už na nic neptá; dotaz, který právě probíhá, může trvat
   `timeout_seconds`.
   Když žádnou nenajde, uvede chyba klíč běhu, který masscan ukazuje jako štítek úlohy. Po
   ztracené odpovědi se sken ještě může spustit.
5. Úloha z odpovědi nebo ta nalezená se porovná s plánem. Úloha ze seznamu se čte pomocí `id` z
   `[federation.scan.events.jobs]` a `job_plan` skeneru. Když se úloha liší, weapon požádá
   skener, aby ji zrušil, a ohlásí, co skener odpověděl. Na konec úlohy
   nečeká. Víc úloh se stejným klíčem je chyba, která je všechny vyjmenuje: weapon požádá
   skener, aby zrušil všechny kromě první, a řekne, která pokračuje.
6. Log úlohu pojmenuje (`remote.emit.started`). Volající, který po spuštění odešel, ji najde tam;
   sken pokračuje.

`rate` ze zakázky platí pro jeden běh. Dva běhy najednou mohou vysílat dvakrát tolik a weapon
je nesčítá. Jestli připojený skener pouští úlohy vedle sebe, určuje jeho vlastní nastavení.
Od nmapu běží v jedné zakázce vždy jen jeden běh a stejně tak jen jeden flow.

`"offline": true` v akci udělá všechno kromě vysílání. Skener, který to neumí, jako
nmap nebo flow, ji odmítne.

## První sken krok za krokem

Účastní se ho dva programy a každý má vlastní omezení. Server masscanu má rozsah, který povolí jeho provozovatel,
a weapon má zakázku. Sken běží jen tam, kde souhlasí oba.

1. Nainstalujte masscan s jeho serverem, `masscand`: jak na to, říká jeho
   [README](https://github.com/korczis/masscan#readme). Spusťte ho ve vlastním terminálu, se
   sítí, kterou smíte skenovat:

   ```bash
   masscand --api --mcp --allow 192.0.2.0/24 --max-rate 100
   ```

2. Ve svém klonu weaponu, na jehož složku `external/masscan` příklad ukazuje, zkopírujte oba ukázkové soubory
   a napište do nich, na čem jste se dohodli:

   ```bash
   cp weapon.example.toml weapon.toml
   cp engagement.example.toml engagement.toml
   export WEAPON_CONFIG="$PWD/weapon.toml"
   ```

   Do `engagement.toml`: adresy, porty, rychlost, nejdelší dobu a konec. Do `weapon.toml`:
   `engagement = "engagement.toml"` a u masscanu
   `allow = ["masscan_scan_start", "masscan_jobs_cancel"]`. Bez `allow` weapon jen plánuje;
   bez zakázky odmítne i plán.

3. Každý nástroj masscanu čeká, dokud ho neschválíte. Vypište si řádky, přečtěte je a ty, se kterými souhlasíte, vložte
   i s nadpisem do `weapon.toml`, u masscanu nad `[federation.scan]`:

   ```bash
   weapon tools masscan --approve
   ```

   Další kroky potřebují `masscan_scan_plan`, `masscan_scan_start`, `masscan_jobs_cancel`, `masscan_jobs_list`,
   `masscan_jobs_events`, `masscan_jobs_get` a `masscan_jobs_results`.

4. Nejdřív se zeptejte, potom skenujte. Odpověď třetího příkazu obsahuje `id` úlohy:

   ```bash
   weapon engagement
   weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}' --plan
   weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}'
   ```

5. Sledujte úlohu do konce a přečtěte si, co našla:

   ```bash
   weapon events masscan <job> --follow
   weapon records masscan <job>
   ```

6. Později, až první úloha skončí, skenujte znovu a obě porovnejte:

   ```bash
   weapon compare masscan <earlier job> <later job>
   ```

K vysílání potřebuje masscan ve vašem systému vlastní práva; která, říká jeho README. `"offline": true` v akci
to celé vyzkouší a nepošle ani paket.

## Sledování skenu

```bash
weapon jobs masscan                      # které úlohy existují, v pořadí skeneru
weapon events masscan <job> --follow     # každá událost až do konce úlohy, každá jako řádek JSON
weapon records masscan <job>             # co úloha našla, po stránkách, i u staré úlohy
weapon stop masscan <job>                # požádá skener, aby ji zrušil
```

`stop` potřebuje mít v `allow` nástroj, který ruší, protože úloha může patřit jinému klientovi. Jeho odpověď říká,
že skener zrušení přijal: `state` je to, co skener říká v tu chvíli, a úloha skončila,
teprve když to řekne sama.

Přes WebSocket `/live` pošle program místní token serveru a dostává události, jak přicházejí:

```json
{ "type": "follow", "id": 1, "local": "<token>", "remote": "masscan", "job": "<job>", "after": 0 }
```

| Odpověď | Co říká |
| --- | --- |
| `event` {name, data} | jedna událost; `masscan.missed` počítá ty, které už skener nemá |
| `at` {cursor, held} | všechno před tímto kurzorem už zaznělo a `held` z toho byly záznamy; přichází po každé stránce, i po prázdné |
| `followed` {job, cursor, held, state, records, partial, missed, lost, unsure, stopped} | konec; na `state` se weapon ptá samotné úlohy, `lost` je true, když jsou pryč události, které `missed` nepočítá, a `unsure`, když se to zjistit nedá |
| `error` {message, cursor, held} | skener se ztratil nebo odpověděl něco neúplného |
| `refused` {message} | sledování vůbec nezačalo |

Každé `id` končí právě jednou z posledních tří. Po ztraceném spojení zahoďte události, které přišly po
posledním `at`, a sledujte znovu s `after` nastaveným na jeho kurzor a s `held` nastaveným na jeho počet záznamů: žádná
událost nechybí a žádná nepřijde dvakrát, dokud si log skeneru drží svá čísla. masscan čísluje události úlohy od
začátku, když se spustí znovu. Konec pak říká `lost`: dozvěděli jste se o méně záznamech, než kolik jich úloha počítá,
nebo log končí před kurzorem. Logu, který mezitím znovu přerostl kurzor, si weapon všimne jen podle toho počtu. Bez
`held` musí každou událost před kurzorem pokládat za záznam, takže ztráta může zůstat skrytá, a konec říká `unsure`.
Žádný skener, který známe, nesděluje, že byl mezitím spuštěn znovu. Skener, který by začal znovu počítat i záznamy
úlohy, by ztrátu před tímto pravidlem skryl.

`weapon events --follow` říká totéž na stderr a uvede příkaz, který přečte záznamy. Když se přeruší, uvede i hodnoty
`--after` a `--held`, se kterými pokračovat.
Živé sledování nikdy nemlčí dlouho: `hello`, první rámec socketu, uvádí v `scanners` u každého skeneru
počet milisekund jako `silence_ms`, podle jeho `timeout_seconds`. Po delším tichu je spojení mrtvé. To
číslo platí i pro skener, který svůj seznam nástrojů rozdělí do mnoha stránek: všechny stránky dohromady mají čas
jednoho dotazu, a to všude ve weaponu.
`{ "type": "unfollow", "id": 1 }` ukončí sledování po stránce, na které právě je.
Jeden socket sleduje nejvýš 4 úlohy a server 16. Skener, který sledování neodpoví do 10
sekund, selhal, i když je `timeout_seconds` delší. Server drží nejvýš 64 socketů a zavře
ten, který nikdy neukázal token, když na něm 10 minut nic nezaznělo. Co čeká na čtenáře, je
omezené počtem rámců i bajtů, takže kdo nečte, zdržuje svá sledování, a socket, který
do 30 sekund nepřijme rámec, se zavře. masscan drží posledních 10 000 událostí úlohy jen
v paměti; po jeho novém spuštění má `records` pořád to, co se našlo. Důvody jsou v ADR
[0007](adr/0007-a-scan-is-followed-over-one-socket.md).

[`follow-scan.rhai`](../examples/pipelines/follow-scan.rhai) dělá totéž jako skript, v editoru nebo
přes `weapon rhai`. [`plan-scan.rhai`](../examples/pipelines/plan-scan.rhai) se zeptá, co by udělal sken celé
zakázky, a [`compare-scans.rhai`](../examples/pipelines/compare-scans.rhai) porovná poslední dva, které skončily.

## V prohlížeči

`weapon serve` vypíše za `console:` adresu. Stránka na ní dělá to, co popisuje tento dokument,
stejnými operacemi a stejným socketem:

- Skenery z konfigurace nabízí podle jména. Když v `allow` chybí nástroj, který spouští, nebo ten, který ruší,
  stránka řekne, který řádek chybí.
- Nad formulářem stojí zakázka. **Plan** se skeneru zeptá, co by udělal; **Start** existuje, jen
  dokud je ve formuláři pořád to, co se naplánovalo.
- Běžící úlohu stránka sleduje a po ztraceném spojení pokračuje od posledního `at`. Hotovou čte pomocí
  `records`, stejně jako úlohu, jejíž události už skener nemá. Konec řekne, zda sken nic
  neposlal, nic nenašel, pokryl jen část nebo ho někdo zastavil.
- **Stop** se nejdřív zeptá, protože úloha může patřit jinému klientovi. Úloha zůstává jako běžící, dokud sama
  neřekne, že skončila.
- Skener, úloha, obě porovnávané úlohy a pohled jsou v adrese, token ne.

Stránka žádný skener nezná. Kde v události stojí adresa, port, stav nebo průběh,
říkají `[federation.scan.records]` a `[federation.scan.events]`; část, kterou tabulka neuvádí,
stránka vynechá.

## Porovnání dvou skenů

```bash
weapon compare masscan <earlier job> <later job>
```

| Pole | Co říká |
| --- | --- |
| `opened`, `closed` | porty otevřené v jednom skenu a ve druhém ne, z každých nejvýš 10 000, přičemž nejdřív přijde po jednom portu od každého hostitele a teprve potom druhý od kteréhokoli; hostitel, který odpověděl na ARP nebo ICMP, tu stojí jako port 0 s `arp` nebo `icmp` |
| `unanswered` | porty otevřené v jednom skenu, které ve druhém nedaly odpověď, takže nikdo neví, zda se změnily; `open_in` je `before` nebo `after`, tedy sken, který viděl port otevřený. Mez je stejná jako u `opened` |
| `caveats` | proč může rozdíl říkat méně, než se zdá: každá výhrada má `code`, své `values` a v `says` totéž anglicky |
| `groups` | hostitelé pozdějšího skenu, kteří odpověděli stejně, a co mají společného |
| `not_grouped` | proč nejsou žádné skupiny, jinak null |

Výhrada upozorní na sken, který neskončil, nic neposlal nebo neuvádí žádný otevřený port, na skeny, které
se ptaly na jiné adresy nebo porty nebo mohly běžet s jinými volbami (obnovený sken pokrývá jen zbytek), na úlohy
zadané v opačném pořadí, na záznamy se stavem, který konfigurace nezná, a na zkrácený seznam.

Které porty nedaly odpověď, říká jen skener, jehož tabulka uvádí `unanswered`: nmap ano, masscan
ne. `silent` ukazuje na jejich počet v úloze; null tam znamená, že je tato úloha říct neumí. U masscanu proto
ztracený paket pořád vypadá jako zavřený port a výhrada to říká.

weapon čte záznamy po stránkách a odpoví chybou, ne kratším rozdílem, když některá stránka
chybí, když počet nesouhlasí s `total` serveru nebo s vlastním číslem úlohy nebo když má úloha víc než 200 000
záznamů nebo 1 000 stránek. Chybou je i úloha s více než 20 000 000 rozsahů portů bez odpovědi. Čtení obou skenů smí
trvat deset minut; na stránku, o kterou už weapon požádal, se ještě
počká.

Dva hostitele weapon spojí, když poslali stejný text pro službu uvedenou ve `steady`. U masscanu je to
`X509`, certifikát. Text SSH v seznamu není: masscan ukládá celou výměnu klíčů, která
se při každém spojení liší, i když je klíč hostitele stejný. Hostitele, kteří žádný takový text neposlali,
spojí, když mají otevřené přesně tytéž porty; odpověď ARP nebo ICMP nespojuje nikoho. **Sken,
který spouští weapon, si o texty neříká**, takže jeho hostitele seskupují jen porty. Certifikáty jsou k dispozici,
když někdo úlohu spustil přímo v masscanu s `banners`. Spojení se řetězí: když A a B sdílejí jeden
certifikát a B a C jiný, jsou všichni tři jedna skupina.

Skupiny hledá [algoglyph](https://github.com/korczis/algoglyph). Načtěte ho jako knihovnu a uveďte ho
řádky z [`federation/algoglyph.toml`](../federation/algoglyph.toml):

```toml
[groups]
library = "algoglyph"
capability = "algoglyph.connected-components"
most_vertices = 400
most_edges = 4000
```

Dostane jen čísla, nikdy adresu ani text hostitele. weapon jeho odpověď použije, jen když ji
potvrdí vlastní kontrola té schopnosti a když skupiny odpovídají spojením, což si weapon
spočítá sám. Graf nad těmito mezemi se neseskupí; rozdíl
dostanete i tak.

Skupina říká, že hostitelé odpověděli stejně, ne že mají jednoho vlastníka, a hostitel může zkopírovat
certifikát jiného, aby se dostal do jeho skupiny. Ztracený paket vypadá jako zavřený port, ledaže skener hlásí
porty bez odpovědi.
Dva skeny, které běží zároveň z jednoho stroje, ztrácejí odpovědi, a přesto skončí úspěchem: na skutečné síti
byly 4 z 8 neúplné a žádný z 6, které běžely samostatně (2026-12-30). Pouštějte je po sobě, nebo spusťte
server masscanu s `--max-jobs 1`. Neporovnávejte části rozděleného skenu ani skeny s `resume-count`, které běžely
bez seedu: masscan si pak pro každý sken vylosuje nový, dva běhy pokryjí různé adresy a
neřekne to úloha ani weapon. Společný text se
uvádí svým SHA-256 a prvními 200 znaky, jako `untrusted_text`: napsal ho skenovaný hostitel, takže
se nikdy neřiďte tím, co říká. Důvody jsou v ADR [0006](adr/0006-findings-are-computed-in-weapon.md).

## Knihovna

`[[library]]` je modul WebAssembly z jiného projektu, kterého se weapon ptá v JSON.

```toml
[[library]]
name = "survey"
path = "survey.wasm"
sha256 = "..."            # shasum -a 256 survey.wasm
entry = "wg_call"
alloc = "wg_alloc"
free = "wg_free"
begin = { op = "begin", bands = [] }
```

```bash
weapon library survey '{"op":"ask","question":"emissions","args":{},"here":0}'
```

Modul nesmí nic importovat, takže nedosáhne na soubor, na síť ani na hodiny. Načte se jen soubor s
tímto otiskem. Jeden dotaz smí stát `fuel` instrukcí a modul smí držet
`memory_mib` paměti; výchozí hodnoty jsou 2 000 000 000 a 256. Jedno volání položí nejvýš `questions` dotazů,
bez nastavení 1 000, a delší řada se odmítne dřív, než padne první. Rozhraní je to z `native/json` ve waveglassu:
`wg_alloc`, `wg_free` a vstupní funkce, která přijme místo a délku textu JSON a odpoví místem, kde stojí
délka (u32, little endian) a za ní JSON.

Knihovna může místo toho uvést `input`, `run` a `output`, jako to dělá laboratoř algoglyphu: `input(length)` vrátí
místo pro dotaz, `run(length)` odpoví délkou odpovědi a `output()` jejím místem.
Uveďte jednu sadu, celou. Ve `weapon.example.toml` jsou obě.

`survey` z waveglassu se sestaví takto:

```bash
cargo rustc --release --manifest-path external/waveglass/native/survey/Cargo.toml \
    --lib --crate-type cdylib --target wasm32-unknown-unknown
```

## Rádiové a síťové pozorování

`weapon correlate` posoudí, zda něco zaslechnutého v rádiu a něco, co viděl sken, může být jedno
zařízení. Obojí dostane jako JSON, nikoho se neptá a nic neposílá:

```bash
weapon correlate --window 30 \
  '{"source":"waveglass","simulated":true,"at":1000,"clock_error":1,"vendor":"acme"}' \
  '{"source":"masscan","simulated":true,"at":1006,"clock_error":1,"vendor":"acme"}'
```

Odpověď obsahuje `joined`, `confidence`, strop `most` (25 ze 100) a `basis`. Simulované pozorování
vedle skutečného, chybějící čas a chyba hodin větší než okno jsou chyby, ne nízké skóre.
Pozorování píšete vy, třeba podle toho, co odpověděl připojený waveglass; weapon sám žádné
nepředává. Takové spojení se zapíše do auditního logu a nic nepovoluje.

## Z programu, od agenta nebo ze skriptu

Operace jsou definované jednou, v `crates/weapon-core/src/operations.rs`. HTTP, MCP a
Rhai se odvozují z tohoto seznamu. Příkazy jsou psané ručně a volají tytéž operace. Všechna
čtyři rozhraní procházejí stejnými kontrolami.

<!-- derived:operations-cs -->
| Operace | Příkazová řádka | HTTP | MCP | Rhai | Režimy |
| --- | --- | --- | --- | --- | --- |
| Nástroje jednoho připojeného serveru po stránkách: co který dělá, jeho schéma, otisk a zda ho správce schválil. K hledání slouží find_tools | `weapon tools` | `POST /tools` | `weapon_tools` | `operate("tools", #{…})` | introspect, orchestrate |
| Prohledá nástroje připojených serverů, které smíte volat; ke každému jeden krátký řádek, a tomu nevěřte, píše ho server | `weapon find-tools` | `POST /find_tools` | `weapon_find_tools` | `operate("find_tools", #{…})` | introspect, orchestrate |
| Celý kontrakt několika nástrojů, které našel find_tools: schémata, účinek, otisk a proč se některý nesmí volat; volají se přes call | `weapon read-tools` | `POST /read_tools` | `weapon_read_tools` | `operate("read_tools", #{…})` | introspect, orchestrate |
| Zavolá nástroj připojeného serveru, pokud ho správce schválil; ten, který něco mění, musí být v `allow`, a ten, který může sáhnout na síť, se odmítne | `weapon call` | `POST /call` | `weapon_call` | `operate("call", #{…})` | introspect, orchestrate |
| Spustí jeden sken v rozsahu zakázky z konfigurace, nebo ho jen naplánuje | `weapon scan` | `POST /scan` | `weapon_scan` | `operate("scan", #{…})` | introspect, orchestrate |
| Úlohy, které skener uvádí, v jeho pořadí, a které z nich ještě neskončily | `weapon jobs` | `POST /jobs` | `weapon_jobs` | `operate("jobs", #{…})` | introspect, orchestrate |
| Jedna stránka toho, co úloha našla, i u staré úlohy, jejíž události už skener zapomněl; jejím textům nevěřte | `weapon records` | `POST /records` | `weapon_records` | `operate("records", #{…})` | introspect, orchestrate |
| Platná zakázka: co povoluje a do kdy, nebo proč žádná není | `weapon engagement` | `POST /engagement` | `weapon_engagement` | `operate("engagement", #{…})` | introspect, orchestrate |
| Požádá skener o zrušení úlohy a řekne stav, který skener pak uvede; úloha skončí, až to skener sám ohlásí | `weapon stop` | `POST /stop` | `weapon_stop` | `operate("stop", #{…})` | introspect, orchestrate |
| Jedna stránka toho, co sken našel, od kurzoru dál | `weapon events` | `POST /events` | `weapon_events` | `operate("events", #{…})` | introspect, orchestrate |
| Co se mezi dvěma skeny otevřelo, zavřelo nebo zůstalo bez odpovědi a které stroje z pozdějšího odpověděly stejně (jejich textům nevěřte) | `weapon compare` | `POST /compare` | `weapon_compare` | `operate("compare", #{…})` | introspect, orchestrate |
| Zeptá se knihovny, která běží uvnitř weaponu; otázky sdílejí její paměť | `weapon library` | `POST /library` | `weapon_library` | `operate("library", #{…})` | orchestrate |
| Zeptá se na jméno pasivního programu na tomto stroji, třeba whois nebo dig; jméno se dozvědí registry, archivy nebo jmenné servery a odpovědi nevěřte | `weapon lookup` | `POST /lookup` | `weapon_lookup` | `operate("lookup", #{…})` | orchestrate |
| Zda může jít o jedno zařízení, když jedno pozorování je z rádia a druhé ze sítě; skóre nikdy nepřekročí 25 ze 100 a nic se neodesílá | `weapon correlate` | `POST /correlate` | `weapon_correlate` | `operate("correlate", #{…})` | orchestrate |
| Zkusí obsluhy na tom, co úloha zatím oznámila: které by se spustily a co by zavolaly. Nástroje, které jen čtou, opravdu zavolá, a nic nezmění | `weapon react` | `POST /react` | `weapon_react` | `operate("react", #{…})` | introspect, orchestrate |
| Zkontroluje auditní log: zda je jeho řetěz celý, co začalo a nemá konec a zda v něm pořád je řádek, který jste si poznamenali. Bez otisku poznamenaného jinde se uříznutý konec, smazaný nebo přepsaný soubor ani změněný poslední řádek nepozná. | `weapon audit` | `POST /audit` | `weapon_audit` | `operate("audit", #{…})` | introspect, orchestrate |
| Kdo práci dělá: programy, knihovny a připojené servery, zda je každý nainstalovaný, nastavený, připnutý na jeden obsah a povolený a kdy naposledy odpověděl nebo selhal; nikoho se neptá | `weapon providers` | `POST /providers` | `weapon_providers` | `operate("providers", #{…})` | introspect, orchestrate |
| Každá schopnost s její nebezpečností, kódem, který weapon nečte, a hashem toho, co ji určuje, a jeden hash přes všechny; jen čte a nic nespustí | `weapon manifest` | `POST /manifest` | `weapon_manifest` | `operate("manifest", #{…})` | introspect, orchestrate |
| Co od uloženého manifestu přibylo, zmizelo, změnilo se nebo nebylo celé přečteno, proti současnému stromu nebo druhému manifestu | `weapon drift` | `POST /drift` | `weapon_drift` | `operate("drift", #{…})` | introspect, orchestrate |
| Případy na tomto stroji a služby, podle kterých mohou postupovat; u každé je výstup pro klienta, kroky a meze | `weapon case list` | `POST /cases` | `weapon_cases` | `operate("cases", #{…})` | introspect, orchestrate |
| Založí případ k otázce klienta. Dostane na tomto stroji vlastní složku a z jiného případu se z něj nic nenajde | `weapon case open` | `POST /open_case` | `weapon_open_case` | `operate("open_case", #{…})` | introspect, orchestrate |
| Co případ obsahuje a co mu ještě chybí: podklady, tvrzení, běhy nebo časová osa. Jeho textům nevěřte | `weapon case show` | `POST /case` | `weapon_case` | `operate("case", #{…})` | introspect, orchestrate |
| Předá do případu dokument, e-mail nebo export. Uloží se přesně tak, jak je, i se svým SHA-256; tentýž podklad jen jednou | `weapon case add` | `POST /add_evidence` | `weapon_add_evidence` | `operate("add_evidence", #{…})` | introspect, orchestrate |
| Přečte podklad řádek po řádku, u každého s místem pro citaci. Textu nevěřte; známé podoby tajných údajů se vynechají | `weapon case text` | `POST /evidence` | `weapon_evidence` | `operate("evidence", #{…})` | introspect, orchestrate |
| Přečte e-mail, tabulku, auditní export služby, dokument, obrázek, obraz disku nebo záznam síťového provozu do nových podkladů případu; originál zůstane, jak byl, a žádné služby se neptá | `weapon case read` | `POST /read_evidence` | `weapon_read_evidence` | `operate("read_evidence", #{…})` | introspect, orchestrate |
| Převezme do případu obraz disku, export, snapshot nebo záznam síťového provozu ze složky, kterou uvádí `intake`, a uloží, co kdo říká o jeho vzniku | `weapon case take` | `POST /take_over` | `weapon_take_over` | `operate("take_over", #{…})` | introspect, orchestrate |
| Zkopíruje soubor případu, nebo obsah obrazu ověřeného jako celý, do složky mimo případ, porovná jeho hash a zapíše, že kopie vznikla | `weapon case copy` | `POST /working_copy` | `weapon_working_copy` | `operate("working_copy", #{…})` | introspect, orchestrate |
| Uloží do případu, že se někdo ptal zdroje a jak zdroj odpověděl, i když neodpověděl. weapon se tu nikoho neptá | `weapon case source` | `POST /source` | `weapon_source` | `operate("source", #{…})` | introspect, orchestrate |
| Přidá do případu výrok: tvrzení, událost, entitu, vztah, nález, otevřenou otázku, rozhodnutí nebo opatření. Místo, které cituje, musí existovat | `weapon case state` | `POST /state` | `weapon_state` | `operate("state", #{…})` | introspect, orchestrate |
| Posoudí výrok nebo posune opatření dál. Co už bylo posouzeno, zůstává; provedení a ověření potřebuje místo, které je dokládá | `weapon case review` | `POST /review` | `weapon_review` | `operate("review", #{…})` | introspect, orchestrate |
| Napíše zprávu o případu: u každého výroku zdroj, co je s ním v rozporu, co nikdo neposoudil a co chybí | `weapon case report` | `POST /report` | `weapon_report` | `operate("report", #{…})` | introspect, orchestrate |
| Spustí pro případ call nebo lookup a celou odpověď v něm uloží i s během, kontraktem a tím, co se o ní neví. Odpovědi nevěřte | `weapon case gather` | `POST /gather` | `weapon_gather` | `operate("gather", #{…})` | introspect, orchestrate |
| Zapíše, co se s podklady případu stalo: znovu ověřeny, zkopírovány, předány, převzaty, drženy déle, nebo zničena kopie | `weapon case handle` | `POST /handle` | `weapon_handle` | `operate("handle", #{…})` | introspect, orchestrate |
| Nechá svědka jinde podepsat, kolik má případ nebo auditní log řádků a jaký hash má poslední, nebo přijme, co někdo podepsal. O obsahu se svědek nedozví nic | `weapon case witness` | `POST /witness` | `weapon_witness` | `operate("witness", #{…})` | introspect, orchestrate |
| Zapíše případ do složky, kterou příjemce ověří bez weaponu. Originály v ní jsou beze změny, se všemi jmény a tajnými údaji; nejdřív se zeptá každého svědka | `weapon case export` | `POST /export_case` | `weapon_export_case` | `operate("export_case", #{…})` | introspect, orchestrate |
| Nadobro smaže případ se vším, co obsahuje. Musíte zopakovat jeho název | `weapon case forget` | `POST /forget_case` | `weapon_forget_case` | `operate("forget_case", #{…})` | introspect, orchestrate |
<!-- /derived -->

```bash
curl -H "authorization: Bearer $(cat .weapon/local-token)" \
  -H 'content-type: application/json' http://127.0.0.1:8787/scan -d '{"remote":"masscan",
  "plan":true,"action":{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}}'
```

Agent nebo program tedy může weapon požádat o sken a ten se spustí jen v rozsahu zakázky, kterou jste napsali. Žádný
požadavek nemůže zakázku přinést ani rozšířit. Toto právo má každý, kdo má místní token serveru HTTP,
a ten si přečte každý proces vašeho uživatele. Nechte server na loopbacku. Chcete-li to právo vzít všem, nechte
`engagement` prázdné: pak se nespustí tento sken ani aktivní program z [arzenálu](arsenal.cs.md).
Když z `allow` vynecháte nástroj, který spouští, zastavíte jen zdejší sken a nmap se spustí i tak, pokud
je zapnutý `modes.elevated`.

## Jak držet server u jeho nástrojů

`weapon tools masscan` odpoví také `contract`, otiskem všeho, co server říká o svých
nástrojích. Zkopírujte ho do `contract` v položce `[[federation]]`. Od té chvíle se server s jinými nástroji,
jinými popisy nebo jinými příznaky odmítá, dokud se na něj znovu nepodíváte a nezkopírujete nový otisk.

## Důkaz, že to funguje

Jako programy jsou připojené i druhý weapon a Majordomus a dostávají jen dotazy, které čtou.
`just neighbours` spustí skutečné servery masscan, waveglass a majordomus, načte knihovny
waveglassu a algoglyphu a projde s nimi cesty popsané výše. CI to dělá při každé změně:
masscan, waveglass a algoglyph pocházejí z připnutých submodulů, majordomus je připnuté vydání a nmap
je balíček systému.
nmap se ptá na samotný stroj a na Linuxu navíc masscan a nmap skenují jako jeden flow v uzavřené
síti uvnitř něj. Žádný paket skenu stroj neopustí. Výsledky skenů masscanu jsou uložené v
[`site/runs.json`](../site/runs.json) a porovnávají se při každém běhu. Jeden z testů spouští samotný sestavený
`weapon` a na každou operaci se ptá všemi čtyřmi cestami: odpovědi se shodují, každý sken je v logu se svou
zakázkou a cíl mimo ni se odmítne všude.

## Meze

Jen IPv4.

Připojenému skeneru, jako je masscan, weapon dobu trvání předá a zkontrolovat ji nemůže, protože ji plán
neuvádí. U nmapu a u flow hlídá čas weapon sám. Konec
zakázky se kontroluje při spuštění, takže úloha, která čeká ve frontě skeneru, může začít později.
A zakázka zavazuje jen operaci `scan` a aktivní programy [arzenálu](arsenal.cs.md):
váš skript nebo recept, který spouští skener sám, se podle ní neposuzuje.
