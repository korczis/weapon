<!-- of: ac68f96f -->
# Jedna událost proti všem mezím: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [bounded-automation](../../../site/i18n/topics/bounded-automation.toml):

- kolik spuštění dovolí z jediné události samotná mez hloubky;
- kolik jich proběhne, kolik se odmítne a kolik se vynechá, když platí i četnost a počet té události, podle
  délky jednoho spuštění, a jak dlouho by to trvalo bez toho počtu;
- od jaké délky spuštění četnost neodmítá nic.

```sh
node docs/experiments/topic-bounded-automation/run.mjs
```

Obsluha je vymyšlená: bere každou událost a vyvolá jich, kolik smí. Skript weapon nespouští a předpokládá, že
odmítnutá událost nestojí žádný čas.
Své pravidlo ověřuje na případech `guard` v souboru [lab-vectors.json](../../../tests/lab-vectors.json), na které
odpovídají i testy v Rustu.

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
