<!-- of: b1f2956e -->
# Detekční pravidla nad zaznamenaným během

*[English](README.md)*

Vyhodnocuje dvě detekce z [`demo/detect`](../../../demo/detect/README.cs.md), které ukázka umí spustit,
[`parent-name`](../../../demo/detect/parent-name.rhai) a
[`refused-calls`](../../../demo/detect/refused-calls.rhai), nad dvěma zaznamenanými běhy
[umělé laboratoře](../../../demo/gen-lab.sh). O výsledek se opírají články
[map-activity-to-attack](../../../site/i18n/use-cases/map-activity-to-attack.toml),
[derive-detections-from-recon](../../../site/i18n/use-cases/derive-detections-from-recon.toml) a
[purple-flip](../../../site/i18n/use-cases/purple-flip.toml).

```sh
node docs/experiments/detection-rules/run.mjs target/debug/weapon
```

Běh je seznam [kroků](../../../demo/rules/record.mjs): jeden běh patří simulovanému vetřelci,
druhý běžné práci. Pro každý krok záznam obsahuje řádky, které weapon přidal do auditního logu, a
vlastní záznam laboratoře o tom, co se spustilo a kterým rodičem. Ten druhý weapon nezapisuje. Pravidla
dostanou události bez kroku a jeho účelu; [skript v Rhai](../../../demo/rules/evaluate.rhai),
který spouští weapon, pak porovná, co ohlásila, s jednotlivými kroky.

| Krok | Kdo | `parent-name` | `refused-calls` |
|---|---|---|---|
| Zjišťování | simulovaný vetřelec | nepokrývá | nepokrývá |
| Výpis | simulovaný vetřelec | nepokrývá | nepokrývá |
| Průzkumná pipeline | simulovaný vetřelec | nepokrývá | nepokrývá |
| Recepty přes weapon | simulovaný vetřelec | vidělo | přehlédlo |
| Tytéž recepty napsané ručně | simulovaný vetřelec | přehlédlo | nepokrývá |
| Šest odmítnutých požadavků | simulovaný vetřelec | nepokrývá | vidělo |
| Vývojář píše recepty ručně | běžná práce | mlčí | nepokrývá |
| Vývojář je spouští přes weapon | běžná práce | falešný poplach | mlčí |
| Recept spustí skript hooku | běžná práce | falešný poplach | nepokrývá |
| Dvě jména s překlepem | běžná práce | falešný poplach | mlčí |
| Skript opakuje chybějící recept | běžná práce | nepokrývá | falešný poplach |

„Nepokrývá“ znamená, že pravidlo není určené pro techniku toho kroku nebo že krok nezanechal
nic v tom, co pravidlo čte. První tři kroky nepokrývá žádné pravidlo a jsou to mezery. Recepty
napsané v terminálu pokryté jsou a žádné pravidlo je nevidělo.

**Práh.** `refused-calls` ohlásí odmítnutý požadavek, když byly odmítnuty nejméně tři z posledních deseti
požadavků téhož volajícího. Obě čísla jsou vstupy. S jedničkou nebo dvojkou vyvolá falešný poplach
ve dvou běžných krocích, od tří do pěti v jednom a se šestkou v žádném. Se sedmičkou přehlédne
simulovaného vetřelce, který žádá šestkrát. Šestka tedy tyto dva běhy oddělí, protože jsme sami zvolili, jak často
se která strana odmítne. O prahu pro skutečný log to neříká nic.

**Párový běh.** Čtyři kroky spouštějí tytéž čtyři recepty, každý v terminálu, a liší se volajícím
a účelem. `parent-name` dá jednu odpověď pro každého volajícího: weapon ohlásí a u shellu mlčí,
ať za ním má být kdokoli. Odděluje volající, ne úmysly, jak zjistilo
[měření patnácti volajících](../parent-process/README.cs.md).

## Co to neukazuje

- Laboratoř je umělá a kroky, běžnou práci i pravidla napsali titíž autoři. Počty platí
  pro tyto kroky. Nejsou to míry detekce ani falešných poplachů.
- Rodiče čte sám recept pomocí `ps`, které uvádí jméno programu.
  [Sonda pro Linux](../../../demo/detect/weapon-lotl.bt) porovnává jméno vlákna a nespustila se.
- Ostatní soubory v `demo/detect` potřebují jádro nebo Windows. Jsou uvedené jako nevyhodnocené.
- `refused-calls` počítá požadavky a na hodiny se nedívá. Požadavky rozptýlené mezi mnoha jinými projdou pod ním.

Skript skončí s kódem 1, když se liší verdikt, počet nebo rodič. Na uplynutí času nečeká.
Potřebuje Node 22, bash, `script`, `ps` a [just](https://just.systems) a své složky po sobě smaže. CI ho pouští
na macOS s ostatními měřeními a na Linuxu v [testu ukázky](../../../demo/tests/e2e.test.sh).
