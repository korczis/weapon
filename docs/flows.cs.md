<!-- of: fce0545d -->
# Flows: skenery za sebou

*[English](flows.md)*

Flow předává stroje, které najde jeden skener, dalšímu, zatímco první ještě běží. masscan hledá
otevřené porty v širokém rozsahu a nmap se podívá zblízka na každý stroj, který nějaký má.

```toml
[[federation]]
name = "look-closer"
url = "local:flow"
allow = ["flow_scan_start", "flow_jobs_cancel"]
steps = [{ scanner = "masscan", ports = "22,80,443" }, { scanner = "nmap" }]

# Níže patří řádky z federation/flow.toml jako [federation.scan].
```

`scanner` je jméno jiné položky `[[federation]]`, jejíž vlastní `allow` musí jmenovat její nástroje pro spuštění
a zrušení. `ports` jsou ty z požadovaných portů, na které se krok dívá; když chybí, dívá se
na všechny. Tabulka je v [`federation/flow.toml`](../federation/flow.toml).

Flow je skener, takže bere stejné příkazy a stejné operace přes HTTP, MCP a Rhai:

```sh
weapon scan look-closer '{"targets":["192.0.2.0/24"],"ports":"1-1000","rate":100,"seconds":600}' --plan
weapon scan look-closer '{"targets":["192.0.2.0/24"],"ports":"1-1000","rate":100,"seconds":600}'
weapon events look-closer JOB --follow
weapon records look-closer JOB
weapon stop look-closer JOB
```

Odpověď na `--plan` nebo na `"plan": true` jmenuje `steps`: u každého kroku jeho `scanner`, jeho `ports` a jeho
podíl na `rate`.

## Co smí

- **Povoluje člověk, nález jen zužuje.** Co skener odpoví, je nedůvěryhodné. Mezi kroky projde jen adresa IPv4,
  a jen taková, která leží v požadovaných cílech a v žádné výjimce.
- **Posuzuje se každá úloha.** Pro každou se znovu přečte zakázka a spotřebuje se jedno povolení. Když soubor
  není ten, se kterým flow začal, nic dalšího se nespustí a co běží, se zastaví.
- **Rychlost se dělí.** Každý krok dostane stejný díl a má vždy jednu úlohu. V jedné zakázce běží
  jeden flow. Sken, který někdo spustí vedle něj, se do jeho rychlosti nepočítá. Krok, který používá
  program z [arzenálu](arsenal.cs.md), počká, až skončí jiný běh takového programu.
- **`seconds` je čas celého flow.** Každý krok po prvním si vezme nejvýš 256 strojů najednou, a ne víc, než kolik
  jeho rychlost stihne ve zbylém čase. Flow, jehož pozdější krok by se v tom čase nestihl podívat ani na jeden stroj,
  se odmítne už v plánu. Když času zbývá málo i na jeden další stroj, co běží, doběhne do konce
  a flow řekne, kolik strojů zbylo. Plán počítá každý krok zvlášť: když je času málo, může
  flow skončit dřív, než na jeho poslední krok dojde.
- **O co krok nikdo nežádal, to se ohlásí.** Záznam o jiné adrese, o stroji z výjimky nebo o portu
  mimo vlastní porty kroku může znamenat, že tam jeho skener něco poslal. Takové záznamy se počítají jako `outside`,
  první z každého kroku se zapíše do auditního logu jako `flow.outside` a žádný neprojde mezi kroky ani nestojí mezi
  záznamy flow. Adresa nebo port, které se nedají přečíst, se počítají mezi ně.
  Flow tím neuspěl. Adresa, kterou nikdo nepovolil, ho ukončí hned. Po záznamu o
  povolené adrese nebo o jiném portu pokračuje, i s novými úlohami, a na konci je neúspěšný.

[`Flow.lean`](../lean/Weapon/Flow.lean) dokazuje první bod pro každý průběh nálezů a také to, že se
žádný stroj nevezme dvakrát, že se na žádný nezapomene, jakmile nic nečeká, a že se díly vejdou do rychlosti.

## Co hlásí

Záznamy flow jsou záznamy jeho posledního kroku a z každého kroku porty bez odpovědi. Vedle nich mají jeho události čtyři vlastní typy;
`scan` je úloha skeneru daného kroku.

| Typ | Kdy | Jeho pole |
| --- | --- | --- |
| `batch` | před spuštěním úlohy | `place`, `scanner`, `key`, `targets` |
| `began` | když skener úlohu pojmenoval | `place`, `scanner`, `key`, `scan` |
| `ended` | když úloha skončila | `place`, `scanner`, `key`, `scan`, `state`, `why` |
| `step` | když je některé číslo nové | `place`, `scanner`, `scan`, `state`, `found`, `hosts`, `waiting`, `done`, `failed`, `not_scanned`, `unanswered`, `outside`, `why` |

`place` čísluje kroky od 1. Čísla v události `step` jsou celkové počty, nikdy rozdíly: počty strojů, kromě
`unanswered`, které počítá porty, a `outside`, které počítá záznamy.
`hosts` je null u prvního kroku, který má místo nich cíle. `not_scanned` je 0, dokud flow
běží. `why` je null, dokud se v tom kroku nic nepokazilo. `state` je
`waiting` před první úlohou, `running`, dokud je některá otevřená, a potom vlastní slovo skeneru pro to, jak
skončila; je `failed`, když se úlohu nepodařilo spustit, a `unknown`, když
skener už neřekne, co se s ní stalo. [`tests/flow-events.json`](../tests/flow-events.json) obsahuje všechny
události flow s neúspěšným krokem, jednoho zastaveného a jednoho úspěšného.

Flow uspěl, jen když jeho první krok skončil dobře a každý stroj, který našel, je v úloze, která skončila
dobře. Jinak, a také když skener ohlásil, o co ho nikdo nežádal, neuspěl a řekne, kolik strojů
je v úloze, která dobře neskončila, a kolik jich žádná úloha nedostala.

Port bez odpovědi nedělá ze svého stroje nalezený. Každý krok takové porty počítá jako `unanswered`
a předává je dál jako záznamy se stavem `filtered`. Počet je null, když skener takové
porty nehlásí, což neznamená, že žádné nebyly. Flow hlásí součet, a null, jakmile má null některý
z jeho kroků. Záznam, který říká jen to, že stroj odpovídá, mezi kroky neprojde.

## Když něco skončí dřív

- **Zastavení**, konec času a změněná zakázka ukončí každou otevřenou úlohu a žádnou další nespustí.
  Skener, který neodpovídá, nezdrží pokyn ostatním. Tomu, který ho ignoruje, se řekne znovu.
- **První krok, který neskončil dobře**, ukončí flow: neví se, co se nenašlo.
- **Skener, kterého se 10 sekund nejde zeptat**, ukončí flow. Úloha může pokračovat a flow to řekne.
- **Flow, jehož proces někdo zabil**, ukončí své otevřené úlohy sám: jeho hlídač, druhý proces, pozná, že
  první je pryč, hned to řekne všem skenerům a konec zapíše. Zkouší to tak dlouho, jak by úloha
  flow mohla běžet. Když byly zabité oba, je flow `lost` a jeho úlohy ukončí `weapon stop`. Flow, jehož
  hlídač je pryč, se zastaví.
- **Spuštění bez odpovědi** může přesto začít úlohu, ledaže se kvůli němu nenavázalo žádné spojení. Flow skončí s `left` nad 0, které
  stojí v záznamu `flow.end` auditního logu, a jeho hlídač
  úlohu dál hledá podle štítku a ukončí ji. Do té doby, nebo do půl minuty po čase
  flow, žádný jiný flow nezačne a `weapon stop` to nezkrátí: ukončí jen úlohu, která začala.

Dokud může běžet úloha dřívějšího flow, další se ve stejné zakázce odmítne, ať žádá kterákoli
konfigurace, a stejně tak dokud v té zakázce běží nmap. `weapon stop` ukončí úlohu, která běží. Když se
jejího skeneru nejde zeptat vůbec, odmítání skončí půl minuty po čase toho flow. Když
skener říká, že úloha běží, odmítání trvá, dokud neřekne něco jiného. Nic se samo neobnovuje ani
neopakuje.

## Meze

- Jiný sken programem z arzenálu, který začne ve stejnou chvíli jako krok, mu může vzít pořadí. Flow
  pak skončí a nespustí se nic, co nebylo povolené.
- Skener, jehož spuštění nepřijímá štítek nebo jehož seznam ho neukazuje, krokem být nemůže: úloha, na jejíž
  spuštění nepřišla odpověď, by se nedala najít.
- masscan hledá otevřené porty, ne stroje. Stroj, který nemá otevřený žádný z požadovaných portů, se nenajde.
- Dva programy z [arzenálu](arsenal.cs.md) nemohou být kroky jednoho flow, protože vždy běží jen jeden z nich.
- Flow nemá zkoušku `offline`, protože ji nemá nmap. `--plan` nic nespouští.

Proč je to postavené takto: [ADR 0009](adr/0009-a-flow-is-a-scanner.md).
