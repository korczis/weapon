<!-- of: cce64882 -->
# Co dostane přísný klient MCP

*[English](README.md)*

Podklad k tématu [mcp-server](../../../site/i18n/topics/mcp-server.toml).

Pro každou zprávu spustí `weapon mcp` ve složce se třemi recepty, zapíše mu jeden řádek a potom vlastní `ping`. Co se
vrátí, posoudí podle pravidel JSON-RPC 2.0 a Model Context Protocolu: jedna odpověď, výsledek nebo chyba a `id`
požadavku, případně null tam, kde ho nelze poznat. Zveřejněný výsledek rozlišuje výsledek, chybu nástroje, chybu
protokolu s kódem, mlčení a konec serveru.

```sh
node docs/experiments/topic-mcp-server/run.mjs target/debug/weapon
```

Zveřejněný výsledek je v `published.json`. Skript s ním měření porovná a skončí s kódem 1, když se něco liší;
`--write` za programem ho obnoví. Před opravami, které k tomuto experimentu patří, server na seznam požadavků a na
holé číslo mlčel, řádek, který není v UTF-8, ho ukončil, požadavek bez metody hlásil jako neznámou metodu
a požadavek bez verze JSON-RPC obsloužil.

Omezení: zprávy jsou vybrané ručně a nejsou vzorkem toho, co posílají skuteční klienti. Každý proces dostane jednu.
Recept se stupněm `high` obsahuje `git push`, weapon ho odmítne a nikdy se nespustí.
