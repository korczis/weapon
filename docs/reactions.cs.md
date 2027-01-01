<!-- of: bdfceb6f -->
# Připojené nástroje a reakce

*[English](reactions.md)*

weapon volá nástroje sousedních serverů MCP a na jejich události spouští obsluhy v Rhai.
Příkazy níže potřebují vaši konfiguraci: `export WEAPON_CONFIG="$PWD/weapon.toml"`.

## Volání nástroje

`weapon tools` a `weapon call` popisuje dokument [Joining another tool](federation.cs.md) (anglicky). Obsluha se
řídí stejným pravidlem: nástroj, který čte, se spustí, nástroj, který mění svůj server, musí stát v `allow`,
a nástroj, který může sáhnout na síť, se odmítne, ať je uvedený, nebo ne.

## Reakce na sken

```sh
weapon react examples/reactions/look-closer.rhai               # zkouška nanečisto, na každé úloze
weapon react examples/reactions/look-closer.rhai --job <id>    # jedna úloha až do konce
weapon react my-handlers.rhai --live                           # provede i volání, která něco mění
```

Bez `--job` sleduje weapon každou úlohu, která je otevřená nebo začne později, dokud ho nepřerušíte.
Úloh, které skončily dřív, si nevšímá. Otevřenou úlohu sleduje od její první události, takže znovu
spuštěné sledování zopakuje události úloh, které jsou stále otevřené. `once` si pamatuje hodnoty napříč všemi
úlohami, posledních 10 000 hodnot každé obsluhy: chcete-li spustit obsluhu jednou za úlohu, přidejte k jejím polím `"job"`.
Událost, které některé pole z `once` chybí, neplatí za opakování ničeho: obsluha se spustí a `without` v jejím
spuštění to pole jmenuje. Překlep v názvu je tak vidět hned na prvním řádku a nic neskryje.
Jak se úlohy vypisují, říká konfigurace v `[federation.scan.events.jobs]` (viz `weapon.example.toml`).

Je-li nastavených víc skenerů, `--remote <name>` určí, který z nich se má sledovat.

Každé spuštění obsluhy se vypíše jako řádek JSON a zapíše do auditního logu. Bez `--live` se nástroj
zavolá jen tehdy, když ho jeho server označuje za pouze čtecí a `effects` neříká, že dělá víc.
Každé jiné volání se jen zaznamená, i když `effects` říká `read`. S `--live` se provede, pokud nástroj smí běžet.
Nástroj, který může sáhnout na síť, se v obsluze odmítne v obou případech: sken začíná jedině přes `weapon scan`, uvnitř zakázky.

HTTP, MCP, WebMCP a `operate` ve skriptu umějí jen zkoušku nanečisto: `POST /react` a `weapon_react`
dostanou `remote`, `job` a text skriptu ve `script`, spustí obsluhy na tom, co úloha dosud ohlásila, a
vrátí `firings`. Nic nesledují a `--live` nemají. Jeden požadavek po
30 sekundách nezačne další spuštění, vypíše jich nejvýš 500 a každému dá 10 sekund, a to i uprostřed
toho, co způsobila jediná událost; `cut` říká, že skončil předčasně.

## Co se odmítlo

Odmítnutá událost sama znovu nepřijde. Reakce proto končí součtem `sum`: příkaz ho vypíše na stderr, i když
sledování ukončí Ctrl-C, a zkouška nanečisto ho má v odpovědi.

| Číslo | Co počítá |
|---|---|
| `run`, `failed` | spuštění, která proběhla, a ta z nich, která skončila chybou |
| `too_deep`, `duplicate`, `rate_limited` | události, které se obsluze odmítly, podle pravidla, které je odmítlo |
| `too_many` | spuštění, která zbývala, když jejich událost dosáhla svého nejvyššího počtu |
| `without_a_field` | události, kterým chybí některé pole z `once` |
| `forgotten_keys` | hodnoty `once` zapomenuté kvůli novějším; přijde-li taková znovu, obsluha se spustí znovu |

Seznam, který obsluha sestavila, je úplný jen tehdy, když jsou `too_many` a `rate_limited` nulové. Záznamy úlohy
jsou úplné vždycky: `weapon records <remote> <job>`.

## Funkce

| Funkce | Co dělá |
|---|---|
| `on(name, handler)` | spustí obsluhu pro události toho jména; `*` na konci zastoupí libovolné zakončení |
| `on(name, #{ once: [...], limit: n }, handler)` | jednou pro každou hodnotu těchto polí, nejvýš `n` krát za minutu |
| `tool(remote, tool, args)` | zavolá připojený nástroj a vrátí jeho odpověď |
| `emit(type, data)` | vyvolá událost `local.<type>` |
| `log(message)` | zapíše do auditního logu |

Události masscanu jsou `masscan.state`, `masscan.progress`, `masscan.record`, `masscan.log` a
`masscan.missed`. Obsluha dostane `event.name`, `event.depth` a `event.data`.

## Meze

- Události vyvolávají další události nejvýš do hloubky 4 a jedna obsluha se spustí nejvýš 60krát za minutu.
- Jedna událost vede nejvýš k 500 spuštěním, počítá se do nich všechno, co obsluhy způsobí, i to, co se
  odmítne, ať každé trvá jakkoli dlouho. Co ještě zbývá, se už nespustí: poslední řádek s verdiktem
  `too_many` říká v `dropped`, kolik toho bylo. Tuto mez mění `script.reaction_firings`.
  `lean/Weapon/Guard.lean` všechny tři meze dokazuje na modelu souborů `guard.rs` a `reactor.rs`.
- Když reakce spustí úlohu na sledovaném skeneru a odpověď tu úlohu pojmenuje, počítají se její
  události o úroveň hlouběji, takže skončí i řetěz úloh, které spouštějí úlohy. weapon ví jen o tom, co spustil
  jeho vlastní běh: úloha, na jejíž spuštění nepřišla odpověď, nebo úloha z doby před restartem má hloubku 0. Každá
  událost takové úlohy smí vést k vlastním 500 spuštěním.
- Sledování se dívá na seznam úloh zhruba každých 5 sekund (`wait_ms`). Každý takový pohled i každé čtení úlohy
  je volání skeneru, které zanechá v auditním logu dva řádky: asi 35 000 denně, když není otevřená žádná úloha.
- Skeneru, který neodpovídá, se weapon zeptá znovu po 10 sekundách a pak čím dál řidčeji, až jednou za
  minutu. Po 10 neúspěšných pohledech v řadě, tedy nejméně po 7 minutách, nebo po neúspěšném prvním pohledu skončí weapon
  s chybou. Úlohu, kterou se nepodaří přečíst třikrát po sobě, opustí a v ostatních pokračuje. masscan
  po restartu čísluje události úlohy znovu, takže konec úlohy, kterou restart přerušil, se neohlásí.
- Jedno spuštění provede nejvýš 20 volání a vyvolá nejvýš 20 událostí, během 120 sekund času skriptu
  a 1 000 000 kroků skriptu. Rozběhnuté vzdálené volání ukončí `timeout_seconds` daného serveru. Včas skončí
  i obsluha, která čeká ve `sleep`.
- Tyto dvě meze mění `script.reaction_seconds` a `script.reaction_operations`. Velikost hodnoty
  a počet proměnných mají stejné meze jako v každém skriptu (`script.text_bytes`, `script.items`,
  `script.variables`).
- Obsluha nemá přístup k shellu, k souborům ani k síti a nemá `import` ani `eval`.
- Co obsluha vypíše přes `print` nebo `debug`, stojí v poli `printed` jejího spuštění a nikdy na
  vlastním řádku, takže se banner se zalomením řádku nemůže vydávat za spuštění. Spuštění si z výpisu nechá omezenou část
  a vynechané řádky spočítá v `left_out`. Co skript vypíše při načítání, jde na stderr.
- Bannery a jména pocházejí ze skenovaných strojů. S `event.data` zacházejte jako s nedůvěryhodným textem.
