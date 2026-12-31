<!-- of: 29ee63e6 -->
# Co zaznamenává auditní log

*[English](README.md)*

Měření, o která se opírá článek `site/i18n/use-cases/invocation-timeline.toml`. Je potřeba Node 22 nebo
novější a `just`. Každý skript pracuje v dočasné složce a na konci ji smaže.

```sh
cargo build -p weapon
node docs/experiments/invocation-log/requests.mjs target/debug/weapon
node docs/experiments/invocation-log/parallel.mjs target/debug/weapon
```

| Skript | Co měří | Zveřejněný výsledek |
|---|---|---|
| `requests.mjs` | řádky, které zanechá 15 požadavků MCP, totéž s logem, do kterého nejde zapsat, co odhalí řetěz hashů nad záznamy a co řekne `weapon audit` o stejných změnách svého vlastního logu | 10 požadavků zanechá řádek, 5 žádný (7 a 8, než se začala zaznamenávat odmítnutí); bez logu se nic nespustí: každé `invoke`, každý příkaz i každý skript, který něco volá, se odmítne, zatímco čtení a skript, který jen zapisuje do logu, projdou; řetěz nepozná uříznutý konec ani přepočítaný řetěz. Pět z těch deseti něco spustilo a zanechá druhý řádek, s koncem. `weapon audit` samotným řetězem nepozná tytéž dvě změny. S hashem posledního řádku, který byl uložený mimo log, najde i ty |
| `parallel.mjs` | záznamy, které sdílejí řádek, po 2 000 voláních HTTP s 1, 4, 8 a 16 klienty | žádné, při dvou záznamech na volání; sestavení z doby před jediným zápisem jich mělo 0, 67, 266 a 564 z 6 000 (tři opakování) |

Skript skončí s kódem 1, když se jeho výsledek liší. Kolik časů stojí mimo pořadí v souboru, závisí na
stroji, proto se ten počet ukazuje, ale neporovnává. Zveřejněno na macOS 26.5.1, Apple silicon s 18 jádry,
27. prosince 2026; `requests.mjs` změřeno znovu 29. prosince 2026, poté co se začala zaznamenávat odmítnutí,
a 30. prosince 2026, poté co přibyly konce a řetěz.
