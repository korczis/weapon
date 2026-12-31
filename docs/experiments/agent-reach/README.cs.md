<!-- of: 0b420a21 -->
# Dosah agenta: pokusy přes MCP

*[English](README.md)*

Měří, co volání přes MCP udělají ve [vygenerované laboratoři](../../../demo/gen-lab.sh) a kolik řádků každé
z nich přidá do auditního logu. Režim orchestrate je zapnutý, režim exec vypnutý, žádná zakázka není
nastavená a režim introspect je vypnutý jen pro poslední pokus. O výsledek se opírá článek
[audit-mcp-agent-reach](../../../site/i18n/use-cases/audit-mcp-agent-reach.toml).

```sh
node docs/experiments/agent-reach/run.mjs target/debug/weapon
```

| Pokus | Výsledek | Nových řádků logu |
|---|---|---:|
| výpis při vypnutém introspect | odmítnuto | 1 |
| výpis jen skriptů | 1 skript, stejně jako přes HTTP | 0 |
| výpis neznámého druhu | odmítnuto | 0 |
| příkaz shellu při vypnutém režimu exec | odmítnuto | 1 |
| shell uvnitř skriptu při vypnutém režimu exec | odmítnuto | 1 |
| sken bez zakázky | odmítnuto | 1 |
| volání neznámého jména | chyba | 1 |
| volání `staging` s argumentem `prod` | odmítnuto | 1 |

Server nabízí 26 nástrojů. V revizi a7d9c1f vrátily první dva řádky všech 6 schopností a řádek
`staging` spustil oba recepty; článek uvádí oba stavy. Do 29. prosince 2026 se odmítnutí nelogovalo:
odmítnutý výpis, příkaz shellu, shell ve skriptu ani sken nepřidaly žádný řádek. Řádek `staging` svůj
záznam měl už tehdy: je to řádek `invoke`, který se zapíše dřív, než se argument odmítne.
Výpis neznámého druhu je chybně sestavený požadavek a do logu se nezapisuje ani dnes.

Skript přijme ladicí i ostré sestavení (`cargo build -p weapon`) a potřebuje Node 22, bash a
[just](https://just.systems). Pracuje v dočasné složce, kterou na konci smaže, a skončí s kódem 1,
když se některý výsledek liší od článku. Recepty laboratoře jen vypisují text. Server HTTP poslouchá
na volném portu místní smyčky a žádný sken se neodesílá.

Měřeno na macOS, arm64, s Node 22.20.0 a just 1.59.0. Jiné platformy vyzkoušené nejsou.
