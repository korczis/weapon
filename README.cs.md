<!-- of: e686b70d -->
# weapon

*[English](README.md)*

[![ci](https://github.com/korczis/weaponized/actions/workflows/ci.yml/badge.svg)](https://github.com/korczis/weaponized/actions/workflows/ci.yml)
[![licence: MIT](https://img.shields.io/badge/license-MIT-6d28d9.svg)](LICENSE)
[![kategorie: penetrační testování](https://img.shields.io/badge/category-penetration%20testing-db2777.svg)](PAPER.cs.md)

**Vaše nástroje na pentest, ovládané jako jeden.** `weapon` je nástroj na penetrační testování napsaný v Rustu. Z jedné
příkazové řádky ovládá skenery, jako je masscan, softwarové rádio i vaše vlastní skripty a všechno to zpřístupňuje
programům přes HTTP a agentům přes MCP. Sken, o který weapon požádáte, začne jen v mezích adres, portů, rychlosti
a času, se kterými klient souhlasil, a co weapon spustí, to se zapíše do logu.
[Váš recept, který skener spouští sám](docs/federation.cs.md#meze), tyto meze nehlídají.

Pro vaše **vlastní** systémy, nebo pro ty, na jejichž testování máte smlouvu.

| Projekt | Co tu dělá |
| --- | --- |
| [masscan](https://korczis.github.io/masscan/) | hledá otevřené porty; weapon ho spouští v mezích zakázky |
| [waveglass](https://korczis.github.io/waveglass/) | slyší, co v okolí vysílá; server a knihovna, kterou weapon načítá |
| [algoglyph](https://korczis.github.io/algoglyph/) | počítá signál uvnitř waveglassu a seskupuje hostitele skenu |
| [Majordomus](https://majordomus.dev) | dohlíží, aby práce na nich všech držela svá pravidla |

- **Web:** <https://weaponized.dev/> se zaznamenaným skenem, články a laboratořemi
- **Připojení nástroje:** [`docs/federation.md`](docs/federation.cs.md)
- **Článek:** [`PAPER.md`](PAPER.cs.md): model hrozeb, ATT&CK, detekce a audit nástroje proti jeho vlastním tvrzením
- **Přednáška:** [`TALK.md`](TALK.cs.md)
- **Ukázka:** [`demo/`](demo/): běh proti syntetické laboratoři bez přihlašovacích údajů, `just demo`

- **Zjišťování jen čte** `justfile`, `Cargo.toml` a skripty. Nativní plugin se pozná ze souboru JSON
  vedle jeho knihovny. Knihovnu otevře jen volání v režimu elevated, a to jen ze složky mimo pracovní prostor,
  kterou určí `plugins_dir`.
- **To, co pracovní prostor nabízí, se dá porovnat.** `weapon manifest` vypíše každou schopnost s jejím nebezpečím
  a s otiskem SHA-256 toho, co ji určuje, a řekne, co nepokrývá. `weapon drift before.json` řekne, co od té doby
  přibylo, zmizelo nebo se změnilo a která část se změnila. `weapon invoke --expect <sha256> <id>` nespustí nic,
  když je definice jiná ([ADR 0013](docs/adr/0013-danger-follows-the-text.md)).
- **Co stojí za weaponem, vám řekne, aniž by se kohokoli ptal.** `weapon providers` vypíše programy, knihovny
  a připojené servery. Zvlášť řekne, zda je každý nainstalovaný, nastavený, připnutý na jeden obsah a povolený
  a kdy podle auditního logu naposledy odpověděl nebo selhal
  ([ADR 0019](docs/adr/0019-the-state-of-a-provider-is-not-one-word.md)).
- **Recept nedostane víc argumentů, než kolik jich bere.** Slovo navíc by `just` spustil jako druhý recept; weapon
  ho odmítne.
- **Argumenty receptu jsou prostá slova.** `just` je vpisuje do textu pro shell. weapon propustí jen písmena ASCII,
  číslice a `_-.,:/@+`, bez pomlčky na začátku, a zbytek odmítne. Jiné slovo potřebuje režim exec a jeho token:
  `x-weapon-token` přes HTTP, `token` přes MCP. Skripty, binárky a pluginy dostávají argumenty jako seznam, který
  žádný shell nečte.
- **Bezpečný ve výchozím nastavení.** Naslouchá jen na adrese loopback; introspect a orchestrate jsou zapnuté,
  libovolný `exec` je vypnutý, dokud ho výslovně nezapnete *a* nechráníte tokenem. Každé volání schopnosti, každý exec
  a každé odmítnutí na bráně se zapíše do auditního logu, do kterého se jen přidává, a stejně tak každé volání
  připojeného serveru nebo knihovny. Úspěšné čtení vlastního registru weaponu se nezapisuje a nezapisuje se ani
  požadavek, který weapon nedokáže přečíst nebo který jmenuje neznámou operaci. Zamítnuté volání je v logu jako
  `refused`, i když šlo o neznámou schopnost, a vstup, který nejde přečíst, v něm ze sebe nenechá nic. Co se spustilo,
  zanechá druhý řádek s návratovým kódem nebo chybou a s dobou běhu. Řádky tvoří řetěz otisků a `weapon audit` řekne,
  kde se láme. Bez otisku poznamenaného jinde se nepozná uříznutý konec, smazaný soubor, přepsaný soubor ani změněný
  poslední řádek, proto si otisk posledního řádku uložte tam, kam nedosáhne nikdo, kdo smí do souboru psát, nebo ho nechte
  přes `weapon audit --witness` podepsat svědkem na jiném stroji. Číst
  soubor může jen váš uživatel. Když se nahrne mnoho volajících bez tokenu, po 60 za minutu se už jen počítají. Brána
  režimu exec je dokázaná v Lean4.
- **Server HTTP se ptá, kdo volá.** Požadavek, který jako svůj původ uvádí cizí webovou stránku, se odmítne a všechno
  kromě GET a HEAD potřebuje místní token, který `weapon serve` vytvoří při každém spuštění. Požadavek bez `Origin`
  projde: program tuto hlavičku neposílá a prohlížeč, který jen načítá obrázek, také ne. Čtení token nepotřebuje
  a soubor, ve kterém token je, přečte každý program, který běží pod vaším uživatelem.
- **Vysoké nebezpečí se ve výchozím nastavení odmítá.** Schopnost se stupněm `high` běží jen
  s `modes.elevated`: nativní pluginy, aktivní programy arzenálu a každý recept nebo skript, v jehož textu či souborech
  je podezřelý příkaz: `git push`, `sudo`, `rm` mimo složku sestavení, stažený soubor, který se spustí, nebo volání,
  kterému weapon nerozumí. Odmítnutí uvede řádek i soubor, který text spouští. Vlastní recept `deploy` v dnešní
  podobě otevřete v konfiguraci oddílem `[danger."<id>"]` s položkami `level`, `why` a jeho `sha256`, na jedno
  spuštění pak přes `WEAPON_ELEVATED=1`. Recept, který weapon nepřečetl celý, třeba proto, že spouští `make` nebo
  `npm`, otevře jen režim elevated.
- **Označení vám pomáhá a není to hranice.** weapon ho čte z textu a škodlivý skript může přehlédnout. `medium`
  znamená: v textu, který weapon dokázal sledovat, není žádný příkaz ze seznamu. Nedokazuje to, že neuškodí.
  Hranicemi jsou token pro exec, režim elevated a zakázka. Uložený skript v Rhai má vždy `medium`: shell nedostane
  a každé jeho volání se posuzuje zvlášť.
- **Kód, který weapon nečte, se uvede a neposuzuje.** Program, který weapon nezná, soubor `.mjs`, binárka Cargo a to,
  co spustí `cargo test`, `make` nebo `npm test`, mají stupeň `medium` a stojí v `unread_code` v seznamu,
  v manifestu i v logu. Toho, kdo může do pracovního prostoru zapsat program, to nezastaví. Příkazy v uvozovkách weapon
  hledá i tam, takže `.mjs` s `exec('git push')` má `high`. Nastavení
  `unread_code = "high"` v `[danger]` to všechno zavře.
- **Sken, o který požádáte weapon, jen v rozsahu zakázky (ADR 0003).** weapon ovládá skutečný server masscan:
  `weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}'`.
  Potřebuje k tomu běžící server masscan a konfiguraci, viz [docs/federation.md](docs/federation.cs.md). Soubor
  provozovatele (`engagement.example.toml`) říká, se kterými adresami, porty, rychlostí a časem klient souhlasil
  a do kdy; žádný požadavek si nemůže přinést vlastní. weapon s ním před spuštěním porovná plán skeneru a po spuštění
  porovná úlohu s plánem. Když se liší, požádá skener o zrušení, a co nemůže zapsat do logu, nespustí. Váš skript,
  který skener spouští sám, jde mimo tuto cestu. Co připojený nástroj dělá, čte weapon z kontraktu jeho serveru. Běžná
  cesta spustí nástroj, který jen čte. Ten, který mění vlastní server, spustí, jen když je uvedený v `allow`, a každý
  jiný odmítne; to drží testy. Na modelu (`lean/Weapon/Egress.lean`) je dokázaná kontrola adres, rychlosti, délky
  a platnosti skenu a kontrola naplánovaných adres. Porty, rychlost v plánu a `offline` drží testy.
- **Sken, který sledujete za běhu (ADR 0007).** `weapon events masscan <job> --follow` vypíše každou událost, jakmile
  přijde, a prohlížeči ji sdělí `/live`. Po ztraceném spojení se pokračuje od kurzoru, a když skener při restartu
  o události přišel, závěr to řekne. `weapon jobs`, `weapon records` a `weapon stop` vypíšou úlohy, přečtou, co některá
  našla, a požádají o její ukončení.
- **Porovnání dvou skenů (ADR 0006).** `weapon compare masscan <earlier job> <later job>` řekne, které porty se
  otevřely a zavřely a kteří hostitelé odpověděli stejně: stejným certifikátem, nebo stejnými otevřenými porty. Skeny,
  které spouští weapon, o certifikáty nežádají, takže se jejich hostitelé seskupují podle portů. weapon čte záznamy
  z masscanu a seznam s mezerou odmítne; hostitele seskupuje algoglyph, který vidí jen čísla, nikdy adresu ani text
  hostitele ([jak](docs/federation.cs.md#porovnání-dvou-skenů)).
- **Programy na tomto stroji, ve stejné zakázce.** `weapon arsenal run nmap 192.0.2.0/28 --ports 80,443
  --rate 100 --seconds 60` spustí nmap v mezích téže zakázky, jen v režimu elevated, a předá mu povolené adresy, porty
  a rychlost. Rychlost musí dodržet nmap sám a opakované pakety SYN, které posílá jádro systému, jdou nad ni. Když
  nmapu vyprší čas nebo když weapon skončí, druhý proces weaponu ho ukončí násilím. Jako `weapon scan nmap` běží
  v podobě úlohy, se stejnými operacemi jako masscan na každém rozhraní, a pokračuje i po konci weaponu, který o něj
  požádal, dokud nevyprší jeho čas nebo ho někdo nezastaví. Programy se spouštějí bez vašeho prostředí, konfigurace
  a klíčů k API. Pasivní programy, jako whois a dig, zakázku nepotřebují a s `weapon lookup` se na ně
  dá ptát i přes HTTP, MCP a Rhai. jq žádný cíl nemá: `weapon arsenal local jq filter=.name input=people.json` pracuje
  s vaším vlastním souborem, jen z příkazového řádku, a nic jiného filtr nepřečte. Vše i s mezemi:
  [`docs/arsenal.md`](docs/arsenal.cs.md).
- **Skenery za sebou.** Flow předává hostitele, které najde masscan, nmapu, zatímco masscan ještě běží. Nález nic
  neotevírá: jen vybírá hostitele z těch, o které jste požádali (`lean/Weapon/Flow.lean`), a každá úloha spotřebuje
  vlastní povolení: [`docs/flows.md`](docs/flows.cs.md).
- **Případ od podkladů ke zprávě.** `weapon case` ukládá, co klient předal, pod SHA-256 a každý výrok o tom cituje
  místo, které existuje. Říká, kdo co posoudil, odlišuje zdroj, který neodpověděl, od zdroje bez záznamu a napíše zprávu
  i s tím, co zůstává otevřené. Předlohou je deset služeb buňky. PDF, dokument Wordu, webovou stránku nebo obrázek pro něj přečte ExifTool, pdftotext,
  Tesseract nebo Pandoc. Program dostane jen obsah, ne cestu k souboru ([ADR 0021](docs/adr/0021-a-document-is-read-by-a-program-that-gets-no-path.md)). Obraz disku nebo záznam síťového provozu
  se přebírá z jediné složky; jeho kopii zkontroluje `ewfverify` nebo `capinfos` a pracovní kopie vznikne jen z obrazu, který je celý
  ([ADR 0025](docs/adr/0025-an-image-is-taken-over-and-copied-when-whole.md)). Kdo se prokáže vlastním tokenem, je uvedený vedle napsaného jména.
  `weapon case export` zapíše složku, kterou příjemce ověří bez weaponu, programem `weapon-verify` nebo jen se `ssh-keygen`:
  [`docs/cases.md`](docs/cases.cs.md).
- **Zásah na spravovaném zařízení.** `weapon case measure` přes Microsoft Defender for Endpoint odpojí zařízení, znovu ho připojí, nebo
  ukončí jeden proces. Jeden člověk zásah autorizuje a jiný ho spustí. Po ztracené odpovědi weapon sám nic znovu neodešle a člověk může až tehdy, když systém řekne, že zásah selhal, nebo ho v seznamu nemá. Zatím se to
  zkoušelo jen proti simulovanému systému ([ADR 0028](docs/adr/0028-a-measure-is-sent-once-and-by-a-second-person.md)).
- **waveglass a jeho knihovna.** weapon se ptá rádiového serveru waveglass, co je v éteru, a průzkumnou knihovnu
  waveglassu načítá jako modul WebAssembly: připnutý otiskem, bez jediného importu, s omezeným počtem instrukcí
  a pamětí (`[[library]]`, `weapon library`).
- **Vyzkoušeno na skutečných programech.** `just neighbours` pustí weapon proti skutečným programům masscan, waveglass,
  majordomus, algoglyph a nmap. Žádný paket skenu neopustí počítač.
- **Korelace mezi vrstvami se stropem skóre (ADR 0001 §3).** `weapon correlate` spojí fyzické (rádiové)
  pozorování, [`Observation`](crates/weapon-core/src/observation.rs), se síťovým podle identity zařízení v časovém okně.
  Pouhá shoda výrobce a časového okna má ale skóre *zastropované* na nízké důvěře
  ([`VENDOR_TIME_CAP`](crates/weapon-core/src/correlation.rs)), takže slabý důkaz zůstane slabý. Spojení se rovnou
  **odmítne** (nejen nízko ohodnotí), když jsou obě pozorování ze stejné vrstvy, když je jedno simulované a druhé
  skutečné, když čas není známý (přehraný záznam) nebo když je chyba hodin větší než okno. Blízkost v čase může skóre
  jen snížit, nikdy zvýšit, a spojení nic nevysílá. HTTP, MCP, Rhai a WebMCP se ptají na totéž. Strop a monotonie v čase
  jsou dokázané v Lean4 (`lean/Weapon/Correlation.lean`). weapon nikdy nedekóduje IQ: fyzické pozorování zapíše člověk
  nebo skript z dekódovaného rámce a samo od sebe se žádné nedodá.
- **Model hrozeb a audit sebe sama.** [`PAPER.md`](PAPER.cs.md) §6 je otevřený audit nástroje proti jeho vlastním
  bezpečnostním tvrzením (CORS a místní token, cesta tokenu k `sh()`, načítání pluginů, `danger`, zápis odmítnutí),
  i s opravami a jejich mezemi.

## Architektura

Jedna binárka (`weapon`) s příkazovou řádkou, HTTP, MCP a Rhai nad pěti knihovnami: `weapon-core`,
`weapon-arsenal`, `weapon-flow`, `weapon-cases` a `weapon-verify`. Ta poslední je i samostatný program pro příjemce exportu. Jak na sebe části navazují a co stojí mezi požadavkem a jeho účinkem:
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.cs.md).

## Co potřebujete

| K čemu | Co nainstalovat |
| --- | --- |
| samotný weapon | unixový systém s gitem a linkerem pro C a Rust přes [rustup](https://rustup.rs), který si vezme verzi určenou v `rust-toolchain.toml` |
| vaše recepty a skripty jako nástroje | to, co je spouští: [just](https://just.systems), `bash` nebo `node` |
| `just coverage` | `cargo install cargo-llvm-cov` |
| `just lean` | Lean přes [elan](https://github.com/leanprover/elan) |
| `just site` a `just gates` | Node 22 nebo novější s npm; `just site-e2e` navíc Chrome nebo Chromium |
| `just hooks` | [Majordomus](https://majordomus.dev) a Node; bez nich recept nic nezmění |
| `just neighbours` | nmap a to, čím se sestavuje masscan a waveglass |

Recept, kterému chybí nástroj, řekne který a jak ho získat. K používání weaponu stačí první řádek.

## Rychlý začátek

```sh
# z naklonovaného repozitáře
cargo install --locked --path crates/weapon

weapon --root . discover              # vypíše schopnosti jako JSON
weapon --root . serve                 # HTTP a Swagger UI na /swagger
weapon --root . mcp                   # MCP přes stdio
```

Agent, který pracuje v tomto klonu, najde týž server přes `.mcp.json`. Claude Code ho přečte a požádá vás o
schválení. Server čte jen tuto složku a `exec` i `elevated` nechává vypnuté, smí ale spouštět recepty a skripty, které
nejsou označené `high`. Spouští nainstalovaný program: po změně weaponu ho nainstalujte znovu.

První sken krok za krokem: [`docs/federation.md`](docs/federation.cs.md#první-sken-krok-za-krokem).

weapon potřebuje unixový systém, třeba Linux nebo macOS: arzenál hlídá své programy pomocí skupin procesů a signálů.

V klonu zkopírujte `weapon.example.toml` do `weapon.toml`. Nastavíte v něm kořen, režimy, meze skriptu, připojené
servery a auditní log ([každé nastavení i s výchozí hodnotou](docs/settings.cs.md)). Soubor pak určete volbou
`--config weapon.toml` nebo proměnnou `WEAPON_CONFIG`. weapon ho sám nehledá, a když soubor, který určíte, nejde přečíst
nebo obsahuje neznámý klíč, skončí. Relativní cesta v něm vychází ze složky, kde soubor leží, jen `modules_dir`
a `rhai_dir` vycházejí z `root`. git ignoruje `weapon.toml` i `engagement.toml`.
Z prostředí ho přebíjejí `WEAPON_ROOT`, `WEAPON_MODULES_DIR`, `WEAPON_BIND`, `WEAPON_LIVE_ORIGINS`, `WEAPON_MAX_DEPTH`,
`WEAPON_EXEC` a `WEAPON_ELEVATED`. Recepty potřebují just 1.36 nebo novější.
Režim `exec` navíc vyžaduje `WEAPON_EXEC_TOKEN` (nikdy ho neukládejte do verzovaného souboru).
`WEAPON_ELEVATED` povolí schopnosti se stupněm `high`. Oba přepínače umějí režim jen zapnout.
Berou `1`, `true`, `yes` nebo `on`, malými písmeny. Proměnná, kterou weapon nedokáže přečíst, třeba
`WEAPON_ELEVATED=TRUE`, ho zastaví s chybou, která proměnnou jmenuje.

`weapon serve` zapíše při každém spuštění nový místní token do souboru `local-token` vedle auditního logu. Přečte ho
jen váš uživatel a server vypíše jeho cestu. Token můžete místo toho určit proměnnou `WEAPON_LOCAL_TOKEN`, pak se ani
nezapíše, ani nevypíše. Druhý server u téhož logu přepíše token prvního: dejte mu `audit_log` v jiné složce. Když
v klonu tohoto repozitáře běží `weapon --root . serve`, zavoláte ho ze stejné složky takto (id vypíše
`weapon --root . list`):

```sh
curl http://127.0.0.1:8787/capabilities      # čtení token nepotřebuje
curl -H "authorization: Bearer $(cat .weapon/local-token)" \
  -H 'content-type: application/json' http://127.0.0.1:8787/invoke \
  -d '{"id":"local-root-just-default"}'
```

Odpověď je 200, když program běžel; jeho vlastní výsledek je v `exit`.
`root` v tom id je složka, kterou jste určili, a id zůstává stejné, ať napíšete `--root .`, nebo její cestu.

## Rozhraní

<!-- derived:surfaces-cs -->
| Rozhraní | Jak | Vstupní body |
| --- | --- | --- |
| Příkazová řádka | `weapon <cmd>` | `discover`, `openapi`, `list`, `describe`, `summary`, `functions`, `invoke`, `manifest`, `providers`, `drift`, `rhai`, `tools`, `find-tools`, `read-tools`, `call`, `scan`, `library`, `jobs`, `records`, `engagement`, `audit`, `stop`, `events`, `compare`, `lookup`, `correlate`, `react`, `case`, `arsenal`, `serve`, `mcp` |
| MCP (stdio) | `weapon mcp` | `weapon_summary`, `weapon_discover`, `weapon_list`, `weapon_describe`, `weapon_invoke`, `weapon_rhai`, `weapon_rhai_check`, `weapon_rhai_functions`, `weapon_exec`, `weapon_tools`, `weapon_find_tools`, `weapon_read_tools`, `weapon_call`, `weapon_scan`, `weapon_jobs`, `weapon_records`, `weapon_engagement`, `weapon_stop`, `weapon_events`, `weapon_compare`, `weapon_library`, `weapon_lookup`, `weapon_correlate`, `weapon_react`, `weapon_audit`, `weapon_providers`, `weapon_manifest`, `weapon_drift`, `weapon_cases`, `weapon_open_case`, `weapon_case`, `weapon_add_evidence`, `weapon_evidence`, `weapon_read_evidence`, `weapon_take_over`, `weapon_working_copy`, `weapon_source`, `weapon_state`, `weapon_review`, `weapon_report`, `weapon_gather`, `weapon_handle`, `weapon_witness`, `weapon_export_case`, `weapon_measure`, `weapon_measure_state`, `weapon_forget_case` |
| HTTP a Swagger | `weapon serve` | `/add_evidence`, `/audit`, `/call`, `/capabilities`, `/capabilities/{id}`, `/case`, `/cases`, `/compare`, `/console`, `/correlate`, `/discover`, `/drift`, `/editor`, `/engagement`, `/events`, `/evidence`, `/exec`, `/export_case`, `/find_tools`, `/forget_case`, `/gather`, `/handle`, `/healthz`, `/invoke`, `/jobs`, `/library`, `/live`, `/lookup`, `/manifest`, `/measure`, `/measure_state`, `/open_case`, `/providers`, `/react`, `/read_evidence`, `/read_tools`, `/records`, `/report`, `/review`, `/rhai`, `/rhai/check`, `/rhai/functions`, `/scan`, `/source`, `/state`, `/stop`, `/summary`, `/take_over`, `/tools`, `/witness`, `/working_copy`; stránka je `/swagger` a dokument vypíše `weapon openapi` |
| Prohlížeč | `weapon serve` | `/console` (Operace jako formuláře, plánování a sledování skenů, porovnání dvou skenů, případy s důkazy a zprávou; stránka nad operacemi a /live); `/editor` (Editor Rhai, stránka, která mluví s /live) |
| WebMCP | `/console` v prohlížeči, který ho má | `weapon_tools`, `weapon_find_tools`, `weapon_read_tools`, `weapon_call`, `weapon_scan`, `weapon_jobs`, `weapon_records`, `weapon_engagement`, `weapon_stop`, `weapon_events`, `weapon_compare`, `weapon_library`, `weapon_lookup`, `weapon_correlate`, `weapon_react`, `weapon_audit`, `weapon_providers`, `weapon_manifest`, `weapon_drift`, `weapon_cases`, `weapon_open_case`, `weapon_case`, `weapon_add_evidence`, `weapon_evidence`, `weapon_read_evidence`, `weapon_take_over`, `weapon_working_copy`, `weapon_source`, `weapon_state`, `weapon_review`, `weapon_report`, `weapon_gather`, `weapon_handle`, `weapon_witness`, `weapon_export_case`, `weapon_measure`, `weapon_measure_state`, `weapon_forget_case` |
<!-- /derived -->

## Konzole

`weapon serve` nabízí také stránku `/console` (`?lang=cs` pro češtinu): otevřete adresu vypsanou za
`console:`. [Vyzkoušejte ji na webu](https://weaponized.dev/topics/scan-console/) nad zaznamenaným skenem,
který nic neposílá.

- **Sken** ukáže zakázku, naplánuje sken a spustí ho jen z plánu přesně těch hodnot, které vidíte. Vypíše úlohy
  skeneru, i ty od jiných klientů, běžící úlohu sleduje, u staré přečte záznamy a než některou zastaví, zeptá se. Když
  spadne spojení, pokračuje tam, kde byl; když skener několik sekund neodpovídá, řekne to. Co jste napsali, zůstane
  v panelu prohlížeče, i po přepnutí jazyka; v prohlížeči, který stránkám nedovolí nic ukládat, jen dokud stránku
  neopustíte.
- **Porovnat** řekne, co se mezi dvěma úlohami otevřelo a zavřelo a kteří hostitelé odpověděli stejně, v tabulce
  i v grafu.
- **Operace** mají jeden formulář pro každou operaci uvedenou výše, vytvořený z jejího JSON Schema, a jeden pro každý
  nástroj připojeného serveru, který weapon smí volat. Totéž volání ukážou přes HTTP, MCP, Rhai a WebMCP.

V prohlížeči, který má [WebMCP](https://webmachinelearning.github.io/webmcp/), nabízí stránka operace agentovi prohlížeče. Co
čte, běží hned. Volání, které něco mění, a sken, který agent naplánoval, čekají, dokud je na stránce nepovolíte. Zbytek
stránky WebMCP nepotřebuje: když se jeho skript nenačte, stránka to řekne a nabídne další pokus.
[Jak se o tom rozhodlo](docs/ARCHITECTURE.cs.md#agent-v-prohlížeči).

Jména, bannery a chyby pocházejí od cizích a ukazují se jen jako text. Stránka nenačítá nic odjinud než ze svého
serveru a nikoho jiného se neptá. Víc říká [docs/federation.md](docs/federation.cs.md#v-prohlížeči).

## Editor Rhai

`weapon serve` nabízí na `/editor` (`?lang=cs` pro češtinu) editor svých skriptů v Rhai. Otevřete adresu, kterou server
vypíše za `editor:`; nese místní token, který potřebují `run` a `save`. Adresa se vypisuje jen v terminálu. Jinak otevřete
`/editor#local=<token>` s tokenem ze souboru.
Editor zvýrazňuje syntaxi, doplňuje nalezené schopnosti, ukazuje chyby už při psaní a umí skript spustit, zastavit
a uložit. Když se CodeMirror nenačte, nahradí ho prosté textové pole, které spouští a ukládá stejně. Editor mluví
s `/live`, WebSocketem s jedním objektem JSON v každém rámci; protokol je popsaný na začátku
`crates/weapon/src/live.rs`. Tentýž socket [sleduje sken](docs/federation.cs.md#sledování-skenu) za běhu. Server přijímá
jen vlastní stránku. Další uveďte v `live_origins` nebo `WEAPON_LIVE_ORIGINS`, oddělené mezerami. `sh()` ve skriptu
spuštěném odtud potřebuje režim exec a token volajícího.

```sh
weapon rhai examples/pipelines/count.rhai           # spustí skript
weapon rhai --check examples/pipelines/count.rhai   # jen řekne, zda ho lze rozebrat
```

Skript dostane tyto funkce a žádné jiné:

<!-- derived:functions-cs -->
| Funkce | Co dělá |
| --- | --- |
| `list() -> array` | Id všech schopností; jen v režimu introspect |
| `count() -> int` | Počet schopností; jen v režimu introspect |
| `invoke(id, args = [], expect = none) -> string` | Spustí schopnost; výsledek vrátí jako text JSON. S `expect`, tedy s otiskem sha256, který o ní řekl manifest, se jiná definice nespustí |
| `sh(command) -> string` | Spustí příkaz v shellu; jen v režimu exec |
| `operate(name, input) -> value` | Provede operaci weaponu: tools, find_tools, read_tools, call, scan, jobs, records, engagement, stop, events, compare, library, lookup, correlate, react, audit, providers, manifest, drift, cases, open_case, case, add_evidence, evidence, read_evidence, take_over, working_copy, source, state, review, report, gather, handle, witness, export_case, measure, measure_state, forget_case |
| `log(value)` | Zapíše řádek do auditního logu |
| `print(value)` | Ukáže hodnotu ve výstupu |
<!-- /derived -->

Co skript vypisuje, jde za běhu na standardní chybový výstup, jeho hodnota na standardní výstup. Přes HTTP a MCP nese
odpověď obojí, jako `printed` a `result`; vypsaný text nad 1 MiB se vynechá a spočítá. Uložený skript volaný svým id
odpovídá stejně, nebere argumenty a shell nedostane.

Text, který není nikde uložený, stránka nahradí, až když se zeptá. Příklad s sebou nikdy nenese jméno svého souboru,
takže ho **Uložit** nemůže zapsat přes váš skript.

Příklady v `examples/pipelines/` jsou přímo ty z editoru a každý běží v
`crates/weapon/tests/examples.rs`. `plan-scan.rhai`, `follow-scan.rhai` a `compare-scans.rhai` se obracejí na skener.
`node scripts/editor-build.mjs` odvozuje soubory, které jsou vložené v serveru (`crates/weapon/assets`), a CI zastaralé
odmítne.

## Web

<https://weaponized.dev/> anglicky a <https://weaponized.dev/cs/> česky.
Vykresluje ho Zola ze složky `site/`, s komponentami Flowbite Pro a s Alpine.js. Každý text je v `site/i18n/` ve dvojici
jazyků; sestavení odmítne jeden bez druhého a nový recept, skript nebo server potřebuje svou větu v obou. Dlaždice
o vašich vlastních nástrojích, o způsobech, jak je volat, a o bráně vedou každá na své téma (`site/i18n/topics/`):
stránku s abstraktem, zdroji a literaturou a tam, kde to dává smysl, i s laboratoří. Testy předkládají laboratořím
a kódu v Rustu stejné případy (`tests/lab-vectors.json`).

Každý graf na webu i v konzoli je jedna komponenta: kreslí ho `site/static/assets/graph.js` a ovládání má vedle
v `parts.js`. Přibližují ho tlačítka, dva prsty nebo Ctrl/⌘ s kolečkem; když je graf vybraný, dělají totéž `+`, `-`
a `0` a šipky jím posouvají. Samotné kolečko a jeden prst vždy posouvají stránku a kresba se řídí velikostí svého rámu.
Když se nenačtou její knihovny, obrázek to řekne, ukáže, kde totéž stojí jako text, a načtení jde zkusit znovu.

**Případy užití** (`site/i18n/use-cases/`) a **použití** (`site/i18n/applications/`) jsou další druhy stránek: práce,
na kterou si čtenář weapon bere, a zakázka, do které se takové práce skládají. **Služby** (`site/i18n/services/`) jsou
to, co klientům nabízíme: co klient dodá a co dostane, o jaký právní základ se služba opírá a kde končí.
Rozbalovací nabídky v navigaci pocházejí z `[[menus]]` v `site/i18n/site.toml`: položka jmenuje druh stránek a její
popisek i obsah se odvodí. Každá stránka má jeden soubor a vykresluje ji `crates/weapon-site/src/cases.rs` stejně jako
témata.

Případ užití je **článek**: otázka, přínosy, související práce, model, metoda, vyhodnocení, meze a ověřená literatura,
s obrázky, tabulkami a rovnicemi, které čísluje sestavení, a s tlačítkem, které ho vytiskne jako PDF.
`crates/weapon-site/src/paper.rs` odmítne článek, kterému některá část chybí (pravidlo
`project.use-case-is-a-paper`). Totéž platí pro každou službu a každé použití a postupně i pro každé téma (pravidlo
`project.every-article-is-a-paper`): všechny kreslí jedna šablona, `site/templates/paper.html`, a článek vede
k dokumentům, testům, větám, benchmarkům, experimentům a operacím API, o které se opírá, nebo řekne, proč některé z nich
být nemůže. Ostatní odmítne `node scripts/gates/papers.mjs`; starší články, které na to zatím nedosáhnou, drží seznam,
který se jen zkracuje. Stránka schopnosti ukazuje, jak ji zavolat a co ji drží, přečtené ze souborů, které ji jmenují
(pravidlo `project.a-capability-shows-what-holds-it`); `node scripts/gates/uses.mjs` odmítne tu, kterou nic nespouští. Měření, o kterých články píšou, jsou skripty v `docs/experiments/`; `just experiments` je
spustí znovu a porovná se zveřejněnými čísly. Použití říká, kam weapon patří a kam *ne*. Každý odkaz mezi případem
a použitím se kontroluje oběma směry, hlas se řídí `docs/register.md` (pojmenovat selhání, doložit kontrolu, uvést mez)
a úvodní stránka k nim vede bílé, šedé i černé čtení.

```sh
just site       # odvodí, vykreslí a zkontroluje, do site/public
just site-e2e   # oba jazyky ve skutečném prohlížeči
```

Vzhled je jeden soubor, `styles/theme.css`: barvy pro světlý a tmavý režim, IBM Plex, rohy, zvýraznění vybraného prvku
a díly, ze kterých jsou stránky složené. `weapon-site look site` běží při každém sestavení a odmítne třídu, styl nebo
barvu mimo něj i každou dvojici písma a podkladu s menším kontrastem, než žádá WCAG 2.2 AA. Úvodní stránka nese živý
registr tohoto repozitáře; `?cap=<id>` v adrese otevře jeho položku.

Věta, která se opírá o test, větu v Leanu nebo experiment, na ně odkazuje, v `site/i18n/` adresou
`test:<suite>/<name>`, a test odkazuje zpátky. Každý z nich má řádek na stránce
[Co je otestováno](https://weaponized.dev/tests/), se zdrojem, způsobem běhu a výsledkem; totéž jako data je
`data/tests.json`. Řádky se čtou ze zdrojů a výsledky z logů toho běhu CI, který web sestavuje
(`scripts/evidence.sh`), takže sestavení zastaví test, na který se odkazuje a který už neexistuje, test, který neprošel,
i neúplný log (pravidlo `project.a-claim-shows-its-test`). Testy v prohlížeči běží na hotovém webu; jejich log se před
nasazením porovná se stránkou. Sestavení na vašem počítači takové logy nemá a jeho stránky to říkají.

Každý kus kódu na webu je jedna komponenta, `Code` v `site/templates/partials/components.html`.
Blok kódu v `site/i18n/` uvádí svůj jazyk; Rhai se bere z `examples/` podle cesty
(`rhai examples/pipelines/careful.rhai` a prázdné tělo), takže stránka ukazuje soubor, který spouští test.
Gramatika Rhai je jeden soubor, `site/editor/rhai.mjs`: čte ji editor a `scripts/site-highlight.mjs` podle ní obarví
sestavené stránky. `weapon-site data` odmítne blok bez jazyka a `weapon-site look` blok mimo komponentu.
`?example=<name>` v adrese stránky s editorem otevře dodávanou pipeline; nespustí ji.

## Připojené nástroje a submoduly (DRY)

`weapon` své sousedy neprogramuje znovu. Každý zůstává samostatným projektem. weapon se k němu dostane jako k serveru
přes MCP, nebo si načte jeho knihovnu WebAssembly. Jeho zdroj je připnutý jako submodul gitu v `external/`:

| Submodul | Co přináší |
| --- | --- |
| [`external/algoglyph`](https://github.com/korczis/algoglyph) | výpočetní jádra algoritmů, načtená jako knihovna WebAssembly |
| [`external/masscan`](https://github.com/korczis/masscan) | skeny portů jako úlohy, přes MCP a HTTP API, v rozsahu, který určil provozovatel |
| [`external/waveglass`](https://github.com/korczis/waveglass) | softwarové rádio, které jen přijímá, přes MCP |
| [`external/majordomus`](https://github.com/korczis/prismatic-majordomus) | vrstva dohledu a řízení (několik GB historie) |

Submodul je připnutý zdroj, ne spojení: běžící server nastavte pod `[[federation]]` ve `weapon.toml`; `weapon tools`
a `weapon call` pak používají jeho nástroje ([jak](docs/federation.cs.md)).

Stáhněte jen submoduly, které potřebujete:

```sh
git clone https://github.com/korczis/weaponized
cd weaponized
git submodule update --init external/algoglyph external/masscan external/waveglass
```

Stažený submodul prochází i zjišťování, takže se jeho recepty a skripty stanou schopnostmi, které může spustit
`weapon invoke`. Výjimkou jsou ty ze serveru, jehož složka je uvedená v `sources`: ty se vypíšou a nespouštějí.

## Laťka kvality (vynucená od prvního dne)

`just verify` spustí to, co CI, kromě benchmarků, skutečných sousedů a produkce. Vedle připnutého Rustu potřebuje: just
1.36, Majordomus, `cargo install cargo-llvm-cov`, Lean přes [elan](https://github.com/leanprover/elan) (verzi určuje
`lean/lean-toolchain`), Node 22 nebo novější s `npm ci` a pro testy v prohlížeči Google Chrome nebo Chromium
z Playwrightu. Sestavení webu si stáhne Zolu ve verzi, kterou určuje `.zola-version`.

- **Brána pokrytí řádků (cíl 100 %)** — `just coverage` / brána v CI (`cargo
  llvm-cov --fail-under-lines 100`). Zdokumentované výjimky: `crates/weapon/src/main.rs`
  (čtení argumentů a rozběh stdin/stdout a socketu) a hranice FFI u `dlopen`; všechno, co volají, je otestované.
- **Benchmarky** — `just bench` (Criterion: zjišťování, tvorba identifikátorů, filtrování, Rhai, auditní log, zakázka,
  čtení, rozdíl a seskupování skenů, případ se zprávou a ověřením jeho exportu, velký soubor v případu, arzenál
  a operace s náhradou za každý program, kterého se ptají). Benchmark knihovny potřebuje `WEAPON_WAVEGLASS_SURVEY`, a když se
  přeskočí, jako v CI, řekne to.
- **Důkazy v Lean4** — `just lean` sestaví `lean/`. Dokázaná je bezpečnostní brána režimu exec (`execAllowed` neplatí,
  dokud není přepínač zapnutý *a* token neprázdný). Brána rozsahu skenu (`lean/Weapon/Egress.lean`) dokazuje, že se
  požadavek povolí, jen když leží v rozsahu, vejde se do rozpočtu, nevypršel a souhlasí jeho nonce, a že se ve všech
  ostatních případech odmítne. `Exclusion.lean` dokazuje, že program dostane přesně ty adresy cíle, které neobsahuje
  žádná výjimka, a `Flow.lean`, že flow předává jen povolené hostitele a žádného dvakrát. Rozdíl dvou skenů
  (`lean/Weapon/Findings.lean`) neztratí nic z přečtených záznamů, dokud se dlouhý seznam nezkrátí, a ze serveru, který
  je vydává popořadě, vrátí čtení všechny, nebo chybu. Skóre korelace mezi vrstvami (`lean/Weapon/Correlation.lean`):
  dokázané je, že spojení podle výrobce a časového okna má strop na nízké důvěře a že ho větší časový odstup nikdy
  nezvýší. `Evidence.lean` dokazuje, že export obstojí jen s údajem
  zvenčí, že svědek nikdy nepodepíše dvě různé minulosti jednoho případu a že agent není druhý posuzující. `Images.lean` dokazuje, že se žádná část obrazu disku nezkopíruje jako celek. `Measures.lean` o svém modelu dokazuje, že ze všech pokynů k jednomu opatření mohl něco způsobit nejvýš ten poslední, pokud to, co selhalo nebo nedorazilo, nic nezpůsobilo. `Cases.lean` dokazuje, že žádné opatření v případu není ověřené, aniž ho někdo autorizoval
  a provedl, a že jediný neúplný běh dělá z celé odpovědi jen část. `Guard.lean` omezuje, jak hluboko a jak často se reakce spouštějí. `Follow.lean` dokazuje, že sledování, které
  pokračuje od svého kurzoru, uslyší každou událost jednou, dokud si log skeneru zachová svá čísla. `Tools.lean` dokazuje,
  že žádný příznak neotevře nástroj, který o sobě říká, že sahá mimo svůj server, `Catalogue.lean`, že žádné širší slovo neotevře nástroj, který jeho server změnil, `Log.lean`, co řetěz auditního logu
  ukáže a co nemůže, `Danger.lean`, jak se z nalezených podezřelých příkazů určí nebezpečí schopnosti a že se změněná definice
  zase zavře, `Arsenal.lean`, že dotaz nikdy nespustí program, který něco vysílá, `Who.lean`, že oprávnění agenta končí
  s oprávněním jeho člověka, `Seen.lean`, že se o poskytovateli řekne, že odpověděl, jen když skončil běh, který se ho ptal, `Handling.lean`, že potvrzení následuje až po předání, a `Live.lean`, že se odmítne požadavek, který uvádí cizí stránku.
- **Veřejný a čistý** — do repozitáře se neukládají žádná vaše data; `scripts/lockfile-public.sh`
  odmítne každý zdroj mimo crates.io a veřejný registr npm.
- **Ukázka od začátku do konce, otestovaná** — `just demo` projde celý postup proti vygenerované syntetické laboratoři;
  `just demo-test` ověří zjišťování, obě pipeline v Rhai a auditní stopu (součást `just verify`).

- **Pravidla jmenují, co je drží** — každé pravidlo v `.ai/repo/rules/project` jmenuje své brány a testy
  a `just gates` odmítne to, které je nejmenuje. Web je ukazuje na stránce pravidel.
- **Dokumenty se řídí kódem** — `just docs-check` porovnává dokumenty s programem: odkazy, cesty, příkazy, volby,
  proměnné a příklady. `just docs` zapisuje seznamy, které umí vypsat program. `just hooks` zajistí, že brána poběží před
  každým commitem a pushem vašeho klonu, a potřebuje [Majordomus](https://majordomus.dev); zruší to
  `git config --unset core.hooksPath`. CI bránu spouští vždy.
- **Dokumenty ve dvou jazycích** — český dokument, třeba [docs/reactions.cs.md](docs/reactions.cs.md), stojí vedle svého
  anglického. `scripts/gates/translations.mjs` ho odmítne, když se angličtina od té doby změnila nebo když se oba liší
  ve jménu, čísle nebo příkazu. Dokumenty bez českého protějšku tvoří seznam, který se jen zkracuje.

- **Hotovo znamená živě** — `majordomus finish --outcome completed` se ptá `scripts/gates/done.mjs` a ten přijme commit,
  jen když je na main, vydává ho produkce a tam prošel ověřením. Ručně se ho zeptá `just done`. Od testů k živému webu
  vede jedno workflow ([jak](docs/ARCHITECTURE.cs.md#jak-se-změna-dostane-na-web)).
- **Web se audituje dvakrát** — audit vlastníka posuzuje sestavení před nasazením a po něm produkci. Jeho seznam
  tolerovaných vad se smí jen zkracovat (`just site-audit`).
- **Tvrzení ukazuje svůj test** — web spojuje větu s testem, větou v Leanu nebo experimentem, o který se opírá. Brána
  dokládá, že uvedený test existuje a prošel; zda větu opravdu podpírá, posuzuje recenzent.
- **Žádná funkce bez svých rozhraní** — `just gates` odmítne příkaz, cestu, nástroj nebo funkci Rhai, které nejmenuje
  žádný soubor v [`.ai/repo/features/`](.ai/repo/features/README.md), i novou mezeru v tamní matici. Co spouští CI
  a hooky, je deklarované v [`.ai/repo/ci/`](.ai/repo/ci/README.md) a porovnává se s workflow.
- **Žádná operace bez toho, co ji drží** — `scripts/gates/operations.mjs` odvodí
  [tabulku](.ai/repo/features/README.md#the-operations) testů u všech dveří, benchmarku a důkazů každé operace
  a odmítne prázdné pole bez napsaného důvodu. Web ukazuje stejnou tabulku.

`just verify` tedy vynechává `just bench`, `just neighbours`, `just done` a porovnání výsledků na webu s logy všech úloh
CI (`weapon-site passed`) a s CI ho porovnává brána. CI spouští i sousedy a z benchmarků krátký běh, jehož časy web ukazuje u článků, které je jmenují.

## Uspořádání

```
crates/weapon-core/   discovery, capability registry, audit, Rhai engine
crates/weapon-arsenal/ the programs of this machine as data, and the gate before them
crates/weapon-cases/  the case of a client: originals, statements, reviews, services as data, the report
crates/weapon-verify/ verifies an exported case without weapon, and signs as a witness
crates/weapon-flow/   runs one of them, keeps its job, stops it, and joins scanners into a flow
crates/weapon/        CLI + MCP (stdio) + HTTP (OpenAPI/Swagger)
lean/                 Lean4 specification and proofs
crates/weapon-site/   derives the website's data and checks the built site
site/                 the website: Zola, Flowbite, Alpine, Cytoscape.js with ELK
styles/               the website's one look
tests/                the website's browser tests
docs/                 architecture, joining another tool, reactions, decisions, experiments
examples/             Rhai pipelines and reactions
federation/           ready configuration for a neighbour
external/             pinned submodules: algoglyph, masscan, waveglass, majordomus
demo/                 end-to-end demo: a synthetic lab, Rhai pipelines, detections
.githooks/            what runs before a commit and a push
.github/              the one CI workflow and an action it uses
.ai/                  the rules, gates, features and workflows of this repository (Majordomus)
scripts/              gates, the site build, the neighbours, experiments and the production check
PAPER.md              academic working paper
TALK.md               CEH / DEFCON-style talk outline
```

## Licence a rozsah

MIT. Je to výzkumný nástroj pro vaše vlastní prostředí, ke kterému máte oprávnění. Zveřejněný engine je obecný: nenese
žádná data svého uživatele a práce pro klienty se nikdy nejmenuje.

## Agenti AI

Na tento repozitář dohlíží Majordomus. Agent začíná v [AGENTS.md](AGENTS.md).
