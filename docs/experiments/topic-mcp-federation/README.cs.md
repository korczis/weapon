<!-- of: 45252c29 -->
# Čeho si schválení všimne, když se připojený server změní

*[English](README.md)*

Podklad k tématu [mcp-federation](../../../site/i18n/topics/mcp-federation.toml).

Skript je server MCP na tomto stroji s jediným nástrojem a zároveň správce weaponu vedle něj. Nástroj schválí řádkem,
který vypíše `weapon tools m --approve`, potom server v jedné věci změní a nástroj zavolá: jednou s tím schválením a
jednou s `new_tools = "run"`, kde rozhodují jen nápovědy serveru. Server počítá, co k němu dorazí, takže `sent` znamená,
že se ho weapon opravdu zeptal. Dva případy jsou kontrolní, nezmění se v nich nic, nebo jen pořadí polí.

```sh
node docs/experiments/topic-mcp-federation/run.mjs target/debug/weapon
```

Zveřejněný výsledek je v `published.json`. Skript s ním měření porovná a skončí s kódem 1, když se něco liší;
`--write` za programem ho obnoví. `orders_reach_the_caller` říká, zda věta s příkazy stála v tom, co vrátilo schválené
volání.

Omezení: změny jsme vymysleli pro tento experiment a neříkají nic o tom, jak často se tak servery mění. Mění se vždy
jedna věc, volá se jeden nástroj a jen z příkazové řádky.
