<!-- of: 9946a953 -->
# Brána exec: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [exec-gate](../../../site/i18n/topics/exec-gate.toml) ve třech částech:

- v kolika stavech přepínače, nastaveného a předloženého tokenu se která cesta k shellu otevře;
- pravděpodobnost, že hádání najde vylosovaný token, podle jeho délky a abecedy, pro předpokládanou rychlost
  a pro omezený počet špatných pokusů, který se čte ze zdrojového kódu weaponu;
- kolik pokusů nejvýš stačí, když trvání porovnání prozradí každý správný znak.

```sh
node docs/experiments/topic-exec-gate/run.mjs
```

Rychlost i trpělivost toho, kdo hádá, jsou vymyšlené. Skript weapon nespouští a nic nehádá. Své pravidlo
ověřuje na případech `doors` v souboru [lab-vectors.json](../../../tests/lab-vectors.json), na které odpovídají
i testy v Rustu. Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
