<!-- of: 2089cc72 -->
# Zopakovat nález: dvacet laboratoří a čtyři vložené změny

*[English](README.md)*

Měří, zda dvacet [vygenerovaných laboratoří](../../../demo/gen-lab.sh) dá stejné artefakty, když se
sjednotí název složky laboratoře a odstraní časová razítka, doby trvání a v logu otisky, které je zahrnují. Dál měří, které artefakty
prozradí záměrně vloženou změnu. O výsledek se opírá článek
[reproduce-a-finding](../../../site/i18n/use-cases/reproduce-a-finding.toml).

```sh
node docs/experiments/reproduce-finding/run.mjs target/debug/weapon
```

| Artefakt | Různých před normalizací | Různých po ní |
|---|---:|---:|
| Soubory laboratoře | 1 | 1 |
| Katalog | 20 | 1 |
| Auditní log | 20 | 1 |
| Výstup obou pipeline | 1 | 1 |
| Výsledek produkčního receptu | 3 | 1 |

Počet před normalizací na posledním řádku závisí na časování, proto se vypisuje, ale neporovnává:
zveřejněná série měla 3 skupiny a pozdější běhy 2 až 14. Ve dvojici katalogů se liší 18 ze 150 řádků.
V první sérii to bylo 19 ze 121, protože weapon tehdy ještě nevolal skript jménem v jeho vlastní složce
ani `just` s přepínačem `--one`. Posledních šest řádků přibylo s popisem, který si schopnost nese ve svém
souboru, a v každé kopii jsou stejné.

| Změna | Katalog | Auditní log | Soubory laboratoře |
|---|---|---|---|
| Přidaný skript | liší se | liší se | liší se |
| Skript téhož jména, který se najde dřív | liší se | stejný | liší se |
| Přejmenovaný recept | liší se | liší se | liší se |
| Upravené tělo receptu | stejný | stejný | liší se |

Skript přijme ladicí i ostré sestavení (`cargo build -p weapon`) a potřebuje Node 22, bash a
[just](https://just.systems). Pracuje v dočasné složce, kterou na konci smaže, a skončí s kódem 1,
když se některý výsledek liší od článku. Recepty laboratoře jen vypisují text.

Měřeno na macOS, arm64, s Node 22.20.0 a just 1.59.0. CI měření opakuje na Macu s x86_64, jiné
platformy vyzkoušené nejsou.
