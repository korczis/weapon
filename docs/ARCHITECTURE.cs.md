<!-- of: acca7b2e -->
# Jak weapon drží pohromadě

*[English](ARCHITECTURE.md)*

Tahle stránka říká, jak na sebe části navazují. Příkazy a konfigurace jsou v
[README](../README.cs.md), důvody v [záznamech rozhodnutí](adr/) a meze každého bezpečnostního
tvrzení v [`PAPER.md`](../PAPER.cs.md), §6. Co ještě neexistuje, je v posledním oddílu.

```mermaid
flowchart TB
  subgraph IN["co weapon umí použít"]
    L["vaše recepty, skripty<br/>a pluginy"]
    F["servery připojené přes MCP<br/>masscan, waveglass, majordomus"]
    W["knihovny uvnitř weaponu<br/>průzkum waveglass, laboratoř algoglyph"]
    P["nainstalované programy<br/>nmap, whois, dig"]
  end
  L --> R["registr schopností"]
  F --> O["operace"]
  W --> O
  P --> N["arzenál"]
  R & O & N --> G["režimy, zakázka, meze"]
  G --> S["příkazová řádka, HTTP, MCP, Rhai"]
  G --> A[/"auditní log"/]
```

## Dva registry a seznam programů

**Schopnosti** se nacházejí, nedeklarují. Zjišťování přečte strom a vypíše recepty, binárky Cargo, skripty
a pipeline v Rhai a nic nespustí. Nativní plugin se pozná ze souboru vedle jeho knihovny ve složce, kterou
provozovatel určí mimo strom; knihovnu otevře jen volání
([`discovery.rs`](../crates/weapon-core/src/discovery.rs),
[`plugin.rs`](../crates/weapon-core/src/plugin.rs)). Každá schopnost má otisk toho, co ji určuje
([`justfile.rs`](../crates/weapon-core/src/justfile.rs) rozebírá recepty), a nebezpečí s důvody: nejdřív znaky v textu,
k nimž patří i to, co se nečte nebo čemu weapon nerozumí ([`signs.rs`](../crates/weapon-core/src/signs.rs)), pak slovo
provozovatele ([`risk.rs`](../crates/weapon-core/src/risk.rs)). Před voláním se její soubory přečtou znovu.
Co schopnost dělá, se čte z jejího vlastního souboru ([`says.rs`](../crates/weapon-core/src/says.rs)): z prvního komentáře
skriptu nebo pipeline, z komentáře nad receptem a z pole `description` balíčku. Každé rozhraní to ukazuje jako
`untrusted_text`, jediný krátký řádek bez řídicích znaků, protože to napsal ten, kdo smí soubor měnit. Není to
pokyn a nebezpečí se podle toho neposuzuje.

**Operace** jsou deklarované jednou, v [`operations.rs`](../crates/weapon-core/src/operations.rs). Sahají na
připojené servery a knihovny, nebo posuzují, co dostanou: `tools`, `find_tools`, `read_tools`, `call`, `scan`,
`jobs`, `records`, `engagement`, `stop`, `events`, `compare`, `library`, `lookup`, `correlate`, `react` a
`audit`; nebo vedou případ: `cases`, `open_case`, `case`, `add_evidence`, `evidence`, `read_evidence`, `take_over`, `working_copy`, `source`, `state`, `review`,
`report`, `gather`, `handle`, `witness`, `export_case`, `measure`, `measure_state` a `forget_case`. `providers` řekne stav programů, knihoven a připojených serverů a žádného z nich se neptá
([`providers.rs`](../crates/weapon-core/src/providers.rs)). Dvě čtou pracovní prostor: `manifest` a `drift`
([`manifest.rs`](../crates/weapon-core/src/manifest.rs)). Každá má jméno, jednu anglickou větu, účinek (`read`, `change` nebo `emit`), JSON Schema svého vstupu
s příkladem a funkci, která ji provede. Operace odpoví jednou; události skenu se čtou po stránkách pomocí
`events` a socket `/live` [je hlásí, jak přicházejí](federation.cs.md#sledování-skenu)
([`follow.rs`](../crates/weapon/src/follow.rs)).

**Arzenál** je třetí, menší seznam: programy tohoto stroje, které weapon spouští sám, v
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs). Spouští je `weapon arsenal` a hlásí události, dokud
program běží ([`arsenal.md`](arsenal.cs.md)); operace `lookup` se zeptá pasivního programu na každém rozhraní.
Aktivní je zároveň skener, `local:nmap`, také na každém rozhraní, a `local:flow` řadí skenery za sebe
([`flows.md`](flows.cs.md)).

**Případy** drží, co klient předal a co se o tom tvrdí. `weapon-cases` posuzuje, co smí přibýt, a zapisuje jednu
složku na případ vedle auditního logu. Operace nad ním jsou v
[`cases.rs`](../crates/weapon-core/src/cases.rs), který si nejdřív ověří režim a zapíše log ([`cases.md`](cases.cs.md)). V [`evidence.rs`](../crates/weapon-core/src/evidence.rs) jsou ty, které
vedou k exportu. Pro jeho příjemce je program `weapon-verify`, který od ostatních nepřebírá žádný kód.

| Rozhraní | Z operací | Psané ručně |
| --- | --- | --- |
| HTTP a OpenAPI | cesty operací, jejich schémata a `x-effect` | cesty nad schopnostmi, Rhai, exec, editor a konzole |
| MCP | jeden nástroj `weapon_*` pro každou operaci, i s příznaky | nástroje nad schopnostmi, `rhai` a `exec` |
| WebMCP, `/console` | tytéž nástroje `weapon_*` operací, jak je uvádí `tools/list` | způsob, jak se volá rozhraní prohlížeče |
| Rhai | `operate(name, input)` dosáhne na všechny | `list`, `count`, `invoke`, `sh`, `log`, `print` |
| Prohlížeč, `/console` | formulář pro každou operaci, z jejího schématu | pohledy, které skeny plánují, sledují a porovnávají |
| Příkazová řádka | příkazy volají operace | argumenty každého příkazu |

## Agent v prohlížeči

[WebMCP](https://webmachinelearning.github.io/webmcp/) dovoluje stránce nabídnout nástroje agentovi, který běží
v prohlížeči čtenáře. Stránka `/console` takto nabízí operace
([`webmcp.js`](../crates/weapon/assets/webmcp.js)). Takový agent jedná s tokenem stránky a zároveň čte, co
napsaly skenované stroje, takže by mu banner mohl zkusit dávat příkazy. Z toho plyne tohle:

- **Nabízejí se jen operace.** Stránka má pro každou z nich formulář a agent nedostane víc, než dávají
  formuláře. `exec`, Rhai (jeho `sh()` spouští programy) a `invoke` se nenabízejí. Seznam pochází
  z `tools/list`; test jmenuje každý vynechaný nástroj i s důvodem.
- **Co čte, běží hned. Zbytek čeká na člověka.** `call`, `stop` a spuštění `scan` ukážou na stránce, co agent
  posílá, s tlačítky **Allow this once** a **Refuse**. První z nich se zpřístupní vteřinu poté, co se panel
  objeví, a stisk, který udělá skript stránky, se nepočítá.
- **Sken začne jen z plánu.** Agent musí nejdřív naplánovat přesně tutéž akci; jeden plán dovolí jedno
  spuštění.
- **Rozhoduje server, jako vždycky.** Volání je týž požadavek, jaký posílá formulář: stejné dveře, token,
  `allow`, zakázka i auditní log. Log mu říká `webmcp`. To jméno je vlastní slovo klienta, takže se podle něj
  nic nepovoluje ani neodmítá.
- **Každá odpověď říká, že je nedůvěryhodná**, v příznacích nástroje i sama v sobě.
- **Bez spojení se nenabízí nic.** Nástroje zmizí se spojením a co čeká, se odmítne. Bez tokenu jsou vypsané,
  ale každé volání se odmítne.
- **Veřejný web nenabízí nic**, protože nemá server.

To udrží agenta, který používá nástroje. Neudrží toho, který navíc hýbe myší ve vašem prohlížeči: ten může
stisknout **Allow** stejně jako **Start**. Co omezuje jeho, omezuje i vás: zakázka a `allow`.

Specifikace uvádí `window.toolManager`. Chrome, na kterém běží CI (153), má místo toho `document.modelContext`, a to
za přepínačem nebo v origin trial. Stránka zná oba a řekne, když prohlížeč nemá ani jeden. Testy volají ten
druhý ve skutečném prohlížeči a volání ukázané na stránce je pro Chrome 155 a novější; ten první má jen náhradu,
která bere to, co říká specifikace.

## Co dělá který soused

Každý je samostatný projekt s vlastní licencí a vlastními pravidly. [Připojit
ho](federation.cs.md) je věc konfigurace: adresa jeho serveru, nebo příkaz, kterým ho weapon
[spustí](federation.cs.md#server-který-je-program).

- **masscan** hledá otevřené porty. Jeho skeny běží jako úlohy a mohou na ně navázat [reakce](reactions.cs.md).
- **waveglass** přijímá rádio. weapon ho volá jako server, nebo si jeho průzkumnou knihovnu načte do sebe.
- **algoglyph** počítá: grafy, statistiku, zpracování signálu. weapon si jeho laboratoř načte jako knihovnu
  a [`compare`](federation.cs.md#porovnání-dvou-skenů) ho nechá seskupit hostitele skenu.
- **majordomus** vede pravidla, brány a záznamy, i pro vlastní repozitář weaponu.

## Co stojí mezi požadavkem a jeho účinkem

1. **Dveře.** Požadavek, který jako svůj původ uvádí cizí webovou stránku, se odmítne a každý požadavek HTTP
   kromě GET a HEAD potřebuje místní token (ADR
   [0004](adr/0004-local-token-and-elevated-mode.md)). GET bez `Origin` dostane odpověď a jen čte. Příkazová
   řádka a `weapon mcp`, který mluví přes stdio, dveře nemají: kdo je spustí, už je váš uživatel.
2. **Režimy.** `introspect` říká, co je vidět; `orchestrate`, `exec` a `elevated` říkají, co smí běžet.
   Operace, která běží a ukazuje souseda nebo zakázku, potřebuje první dva. Skript, který smí běžet, skončí na
   mezích z `[script]`, a také když odejde ten, kdo ho volal; sken, jehož volající je pryč, se nespustí. Recept,
   jehož argumenty `just` vkládá do shellu, dostane jen prostá slova, pokud není zapnutý režim exec a předložený
   jeho token. Schopnost označená `high` čeká na `elevated` a ta, jejíž volající čeká jiný otisk, se odmítne.
3. **Účinek.** `call` spustí nástroj, který něco mění, jen když to konfigurace dovolí, a nikdy ne ten, který
   může sáhnout na síť.
4. **Zakázka.** `scan` a aktivní programy arzenálu běží jen v rozsahu zakázky provozovatele: cíle, porty,
   rychlost, čas.
5. **Auditní log.** Nejdřív se zapíše záměr; když to nejde, nic se nespustí. Druhý řádek řekne, jak to skončilo
   ([víc](#auditní-log)).

Zakázka platí pro ty dvě věci a pro nic jiného. Pasivní programy arzenálu, jako `whois`, se bez ní ptají třetích
stran. **Váš recept, skript ani zkompilovaný program, který sahá na síť, se podle ní nekontroluje.** weapon ho
spustí jako každý jiný program, takže za to, kam dosáhne, odpovídáte vy.

Lean dokazuje modely těchto rozhodnutí, v [`lean/Weapon/`](../lean/Weapon): režim exec
(`Basic`), rozsah skenu (`Egress`), sítě, které program arzenálu dostane po odečtení vyloučených adres
(`Exclusion`), stroje, které jeden skener předá dalšímu (`Flow`), meze reakcí (`Guard`), původ webových
stránek (`Live`), účinek nástroje připojeného serveru a režimy, které operace potřebuje (`Tools`), schválení takového nástroje a délka stránky nástrojů (`Catalogue`), strop skóre
korelace (`Correlation`), rozdíl dvou skenů (`Findings`), sledování, které pokračuje po přerušeném spojení
(`Follow`), to, jak se z nalezených znaků určí nebezpečí schopnosti (`Danger`), řetěz auditního logu (`Log`), revize případu s tím, co říká několik běhů dohromady (`Cases`), to, co smí příjemce vyvodit z exportu (`Evidence`), kdy se spustí program arzenálu (`Arsenal`), čí oprávnění platí (`Who`), co log říká o poskytovateli (`Seen`), co se smí zapsat o materiálu případu (`Handling`), kdy je obraz disku celý a smí se zkopírovat (`Images`) a kdy se zásah na zařízení smí odeslat znovu (`Measures`). Důkazy jsou o modelech. Případy v
[`tests/proof-cases.json`](../tests/proof-cases.json) píší modely, každý z nich, a předkládají se jejich kódu
v Rustu, takže konstanta nebo porovnání, které se změní jen na jedné straně, neprojde. Model, který žádný
případ nesdílí, se odmítne. U `Egress` navíc [vyčerpávající porovnání](experiments/scope-gate/README.cs.md) pouští
kód v Rustu proti prostým množinám adres. Čeho se žádný případ nedotkne, to porovnává čtenář.

## Auditní log

Jeden řádek JSON na každý záznam, v [`audit.rs`](../crates/weapon-core/src/audit.rs):

```json
{"action":"invoke","caller":"mcp","detail":{"args":[],"id":"local-root-just-test"},"n":12,"prev":"9c1f…","salt":"51d0…","ts":"…"}
{"action":"end","caller":"mcp","detail":{"exit":0,"ms":41},"n":13,"of":"e07a…","prev":"e07a…","salt":"c8b2…","ts":"…"}
```

- **Každý začátek má konec.** Co něco spouští, zapíše svůj řádek předem a druhý, když je po všem: `of` je otisk
  prvního, `exit` návratový kód nebo `error` druh chyby, `ms` doba běhu, která chybí, když musel konec zapsat jiný
  proces, a `cut` říká, zda chybí část výstupu, tam, kde se to zjišťovalo. Zbytek jsou počty a id úlohy. Výstup
  ani text chyby se nezapisují, protože obojí může obsahovat slova skeneru; text je v odpovědi. Akce je `end`, nebo
  `arsenal.end`, `flow.end` a `follow.end`. Konec zanechá i panika weaponu. Sken u připojeného skeneru pro log
  končí, když skener odpoví na spuštění; úloha tam pokračuje.
- **Řetěz.** `n` počítá řádky a `prev` je SHA-256 předchozího řádku i s jeho koncem řádku:
  `tail -n 1 .weapon/audit.jsonl | shasum -a 256` dá `prev` toho dalšího. Řádek, který nejde přečíst, třeba uříznutý
  pádem, je pokrytý společně s řádkem před ním, nebo na začátku souboru prvním řádkem po něm. V logu z doby před
  řetězem začíná řetěz prvním novým řádkem.
- **Sůl.** Každý řádek obsahuje náhodné bity ze systému, které žádná odpověď nevydá. `weapon audit` říká otisky
  a bez soli by volající mohl zkoušet vstupy, dokud by některý neseděl na otisk cizího řádku.
- **Zámek.** Soubor je zamčený od přečtení posledního řádku do konce toho nového. Volání čeká nejvýš několik sekund
  a pak se nespustí; zastavení čeká půl sekundy a pak se pošle bez svého řádku. Soubor, který mezitím někdo přesunul,
  už žádný řádek nedostane. Roura, kterou nikdo nečte, se vzdá za stejnou dobu. U dveří HTTP čekají na log
  najednou nejvýš čtyři cizí a ostatní se jen počítají.
- **Server, kterému někdo řekne, aby skončil.** Po SIGTERM a Ctrl-C `weapon serve` a `weapon mcp` už nic nespustí
  a požádají programy, které běží, aby skončily, se vším, co spustily ve své skupině procesů. Když program skončí,
  zbytek jeho skupiny se ukončí násilím. Po dvou sekundách ukončí násilím všechno, co zbylo, a po další zapíšou
  „weapon was stopped“ jako konec všeho, co ho ještě nemá, třeba volání souseda, jehož práce tam může pokračovat.
  Návratový kód je 0, nebo 1, když server selhal už předtím, třeba když odpovědi `weapon mcp` nikdo nečte.
- **Běh, který se vede jako úloha**, tedy flow nebo program arzenálu, patří vlastnímu procesu, svému správci
  ([`keep.rs`](../crates/weapon-flow/src/keep.rs)). Hranicí mezi oběma je jedno slovo. Správce běh nejdřív posoudí,
  u flow tak, že si od každého skeneru vyžádá plán, řekne, že je připravený, a čeká. Ten, kdo o běh požádal, odpoví
  `go`, pokud mu mezitím nikdo neřekl, aby skončil. Před tím slovem běh patří jemu: když mu někdo řekne, aby skončil,
  nebo když skončí jakkoli jinak, skončí i správce, zapíše konce toho, oč žádal, a nic se nespustí. Po tom slově běh
  začal. Pokračuje bez serveru, jak říká [ADR 0009](adr/0009-a-flow-is-a-scanner.md), a ukončí ho `weapon stop`.
- **Konec, který log nepřijal**, protože ho jiný proces držel déle, než konec čeká, zůstane v paměti a zapíše se před
  dalším řádkem tohoto procesu nebo při zastavení serveru, s `late`: jeho čas je čas zápisu. Drží se jich nejvýš 64
  a `ends_lost` v dalším říká, kolik jich bylo navíc. Příkaz, který mezitím skončí, nebo weapon, který někdo zabije,
  o ně přijde.
- **Co vlastní řádek nemá.** Běh prostého skriptu Rhai přes `weapon rhai`, `/rhai`, `/live` nebo `weapon_rhai` ho nemá,
  ani pro začátek, ani pro konec. Každá schopnost, příkaz a volání souseda, které udělá, má své dva řádky. Uložený
  skript spuštěný jako schopnost má dva řádky `invoke`.
- **Co je moc dlouhé.** Řádek má největší délku, `MOST_LINE`. Požadavek, který by potřeboval delší, se nespustí
  a zanechá řádek `refused` se svou délkou.
- **`weapon audit`** ([`chain.rs`](../crates/weapon-core/src/chain.rs)) čte log řádek po řádku: zda je řetěz celý, jak
  často se láme, kde a proč, co začalo a nemá konec, konce, které nepatří k žádnému začátku nebo k takovému, který už
  konec měl, řádky z doby před řetězem, ty, které nejdou přečíst, a otisk posledního řádku. Žádný zlom nezakryje
  pozdější. Počítá také řádky, které jsou starší než ten před nimi, třeba když někdo posunul hodiny zpátky. V serveru
  běží vždy jedna kontrola a skončí, když odejde ten, kdo o ni požádal, nebo když vyprší čas jeho skriptu. S `--hash`
  nebo `--line` řekne i to, zda log pořád obsahuje řádek, který jste si poznamenali, a od kterého řádku se před ním
  nic nezměnilo. Skončí s 0, když je řetěz celý, s 1, když je přerušený, poznamenaný řádek v logu není nebo log nejde
  přečíst, a s 3, když nemá číslo žádný řádek nebo některé nejdou přečíst.
- **`weapon audit --witness`** nechá každý `[[witness]]` s polem `command` podepsat počet řádků a otisk posledního, a to
  stejným prohlášením, programem a kontrolou jako u případu ([ADR 0023](adr/0023-an-export-is-verified-without-weapon.md)).
  Na ostatních rozhraních dělá totéž operace `witness` bez pole `case` a `--signed FILE` převezme text, který někdo podepsal ručně.
  Prohlášení leží vedle logu v `<audit_log>.statements`. `audit` pak řekne, který poslední řádek některé z nich potvrzuje
  (`confirmed`), kdo a kdy ho podepsal a kolik řádků přibylo potom (`after`). Prohlášení, kterému log odporuje, uvede v
  `denied`, stav je `broken` a takový log už nikdo podepsat nedostane. Počítají se jen prohlášení se správným podpisem. Nedostupného svědka odpověď uvede a nic
  se kvůli němu nezastaví.
- **Odložení logu.** V prohlášení se log jmenuje podle otisku prvního řádku svého řetězu. Nový soubor je tedy jiný log a žádný svědek
  neřekne, že se ten starý zkrátil. Ke starému souboru přesuňte i `<audit_log>.statements`, ať ho jde později zkontrolovat. Do té
  doby `audit` v `other_logs` uvádí, o kolika jiných lozích tam prohlášení leží. Kdo log přepíše od prvního řádku, vyrobí také jiný log: nemá potvrzení
  a nic mu neodporuje.

**Co neukáže.** Bez otisku poznamenaného jinde se nepozná uříznutý konec, smazaný soubor, přepsaný soubor ani změněný
poslední řádek. Kdo smí do souboru psát, dokáže všechno z toho a řetěz je po dalším volání celý, nebo říká `none`:

- napsat od kteréhokoli řádku nový řetěz, uříznout konec, nebo soubor smazat, načež začne nový;
- změnit poslední řádek nebo ho přepsat něčím, co nejde přečíst;
- sebrat čísla všem řádkům, takže log vypadá jako z doby před řetězem. `none` proto znamená nezkontrolováno a má
  vlastní návratový kód.

Nechte log podepsat svědkem nebo si čas od času poznamenejte `last.hash` tam, kam nemohou psát (u řádku bez soli je null, protože jeho otisk by mohl
prozradit, co v něm stojí), nebo posílejte řádky na jiný stroj. Klíč tu není, protože by ležel vedle souboru.

- Řádek se předá systému a nevynucuje se jeho zápis na disk. Při výpadku proudu se mohou poslední řádky ztratit
  a řetěz je bez nich celý.
- Začátek bez konce může být běh, který ještě trvá, weapon, který někdo zabil (SIGKILL), kterému se zavřel terminál nebo
  který spadl, nebo konec, který nešel zapsat. Kontrola neřekne, co z toho to je. Program, který weapon spustil, může
  běžet dál, protože ho nic neukončí.
- Zařízení nebo roura místo logu řetěz nemá. Roura přijme vcelku jen řádek do `PIPE_BUF`, jehož velikost určuje systém
  (řekne ji `getconf PIPE_BUF /`), a delší řádky několika pisatelů by se promíchaly. Volání, jehož řádek by byl delší,
  se tam nespustí a zanechá řádek `refused` se svou délkou; delší konec si nechá důvod a řekne `shortened`.
- Řádky staršího weaponu nemají číslo. Kde takový píše do stejného souboru, řetěz se zlomí a začne znovu.

## Od věty k jejímu testu

Web ukazuje, o co se jeho věty opírají. `crates/weapon-site` čte testy, věty v Leanu a experimenty z jejich zdrojů
(`suites.rs`) a jejich výsledky z logů, které si uložily úlohy téhož běhu CI (`results.rs`). Obojí musí obsahovat
stejné testy, takže nezůstane bez povšimnutí nový test ani ztracený řádek. Text jmenuje test a stránka jeho sady
vypisuje věty, které to dělají.

Výsledek říká, jak vznikl: na skutečném kódu, se skutečným sousedem, s náhradou, pro model, nebo měřením. Říká, že test
prošel, než se tahle verze zveřejnila. Neříká, že věta z testu plyne, což posuzuje recenzent, ani že se cokoli
zkoušelo na síti čtenáře.

## Jak se změna dostane na web

Od testů k živému webu vede jedno workflow, `ci`: brány Rustu, skuteční sousedé, důkazy, benchmarky a experimenty článků, pak web
a na main nakonec nasazení a kontrola produkce.

- Nic, čemu neprošly testy, se nezveřejní a starší commit nikdy nenahradí novější web.
- Dvě sloučení za sebou skončí tím novějším. Starší běh se může zastavit před nasazením; jeho commit se zveřejní
  s novějším.
- **Vědomá volba: bez iMacu vlastníka se nic nenasadí.** Experimenty potřebují macOS a běží jen tam a web na ně čeká
  jako na každý jiný test. Dokud je ten stroj mimo provoz, běh na něj čeká. Druhou možností by bylo zveřejňovat články,
  jejichž výsledky nikdo znovu nezměřil.

Co odmítá který krok, je v [`.ai/repo/ci/`](../.ai/repo/ci/README.md).

## Co tu není

- Způsob, jak by soused předal rádiové pozorování. `weapon correlate` posuzuje dvojici, kterou napsal člověk nebo
  skript ([`correlation.rs`](../crates/weapon-core/src/correlation.rs)).
- Typované boxy propojené dráty ve vizuálním editoru.
- Výchozí hodnoty, jednotky a konflikty parametrů ve schématech operací.
- Příkazová řádka odvozená z operací.
- Vlastní smlouva pro dotazy do veřejných rejstříků, navržená v ADR [0005](adr/0005-osint-tool-contract.md).
  Dotaz přes připojený server je otevřený od ADR [0020](adr/0020-a-joined-lookup-is-named.md).
