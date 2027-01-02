<!-- of: eb4014c9 -->
# Dokument OpenAPI a běžící server

*[English](README.md)*

Podklad k tématu [http-openapi](../../../site/i18n/topics/http-openapi.toml).

Spustí `weapon serve` na volném portu tohoto stroje, přečte `/openapi.json` a zeptá se každé operace, která v něm je:
jednou podle dokumentu a potom s požadavkem pokaženým vždy na jednom místě. U každého druhu počítá, kolik požadavků
poslal, kolik z nich dostalo stav, který dokument u té operace uvádí, a kolik odpovědí říká důvod v poli `error`.
Spočítá také úspěšné odpovědi, které mají schéma, a vypíše adresy, které server obsluhuje mimo dokument.

```sh
node docs/experiments/topic-http-openapi/run.mjs target/debug/weapon
```

Zveřejněný výsledek je v `published.json`. Skript s ním měření porovná a skončí s kódem 1, když se něco liší. Počty se
řídí tabulkou cest, takže je nová cesta změní; `--write` za programem je obnoví a tabulky tématu se pak upraví podle
`docs/claims.toml`.

Omezení: server nenajde žádný program ke spuštění a nemá připojený server, takže nic neopustí tento stroj a žádná
operace neudělá skutečnou práci. Zkouší se vždy jedna chyba. Stavu, který dokument uvádí a server ho nikdy nevrátí, si
skript nevšimne.
