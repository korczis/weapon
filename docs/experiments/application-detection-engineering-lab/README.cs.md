<!-- of: 0ba8e00a -->
# Detekční laboratoř: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad aplikace
[detection-engineering-lab](../../../site/i18n/applications/detection-engineering-lab.toml) ve třech částech:

- četnost planých poplachů širokého pravidla převáženou ze skladby běžné práce v laboratoři na skladbu
  v síti, s rozmezím pro třídu, kterou nikdo nezahrál, a podíl jeho poplachů, které jsou skutečné;
- co zaručuje pravidlo bez planého poplachu, kolik tichých kroků by potřebovalo při třech podílech
  nepřátelských spuštění a co zbude, když jsou kroky opakováním několika skriptů;
- tři případy, ve kterých laboratoř klame nebo odpověď nedá: dvojice kroků, nejlepší z dvaceti pravidel
  a nepřátelské kroky, po kterých nezbyla událost.

```sh
node docs/experiments/application-detection-engineering-lab/run.mjs
```

Laboratoř, síť, četnosti i podíly jsou vymyšlené. Nepopisují žádnou firmu a neodhadují žádné pravidlo
z tohoto repozitáře. Skript přečte článek, hledá každé číslo v anglickém i českém textu a skončí s kódem 1,
když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
