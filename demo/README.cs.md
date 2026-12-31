<!-- of: 67a15018 -->
# weapon: ukázka od začátku do konce

*[English](README.md)*

Opakovatelná ukázka vzoru `weapon` pro publikum z bezpečnosti, na **umělém prostředí, které patří autorovi**:
zjistit, co se dá na vývojářově stroji spustit, složit to pipeline v Rhai
tak, jak by to udělal agent, sledovat auditní stopu a podívat se, co ze zaznamenaného běhu
vyčtou dvě detekční pravidla. Detekce pro jádro nebo pro
Windows ve složce `detect/` jsou samostatné soubory, které si načtete sami.

Doprovází pracovní článek (`../PAPER.md`) a osnovu přednášky
(`../TALK.md`).

## Bezpečnost a rozsah

- Laboratoř je **vygenerovaná a na jedno použití**; `just demo` ji vytvoří znovu a nechá ji na místě. Její recepty pomocí `echo` jen předstírají
  nasazení, práci s databází a SSH a v laboratoři si poznamenají, že běžely. Jediné „tajemství“ je **neškodný řetězec, který slouží jako návnada**.
- **Nejsou tu skutečné přihlašovací údaje, skutečné stroje ani data třetích stran** a
  nic zde nemíří na žádného člověka ani na systém, který vám nepatří.
- Režim `exec` zůstává **vypnutý**; ukázka potřebuje jen `introspect` + `orchestrate`.

## Spuštění

```sh
just demo                      # laboratoř + průzkum + skládání + audit + pravidla
just demo-test                 # kontroly nad celým průběhem
# nebo přímo, po cargo build -p weapon:
bash demo/e2e.sh
bash demo/tests/e2e.test.sh
# jen pravidla, zde s jiným prahem
node demo/rules/run.mjs target/debug/weapon --at-least 6 --among 10
```

`just` musí být v PATH, protože pipeline spouštějí recepty, a pravidla potřebují Node 22 nebo novější.

## Co tu je

| Cesta | K čemu je |
| --- | --- |
| `gen-lab.sh` | vytvoří umělou laboratoř v `target/weapon-lab` |
| `pipelines/recon.rhai` | průzkum, který jen čte: spočítá schopnosti a zapíše to do auditu |
| `pipelines/pivot-map.rhai` | složí předstírané přechody přes nasazení, databázi a SSH |
| `e2e.sh` | celý průběh v pěti fázích (průzkum → souhrn → skládání → audit → pravidla) |
| `detect/` | detekce (§7): pro Sysmon, auditd a bpftrace a dvě pravidla, která ukázka vyhodnocuje |
| `rules/record.mjs` | přehraje simulovaného vetřelce a běžnou práci a obojí zaznamená |
| `rules/evaluate.rhai` | spustí pravidla nad záznamem, ve weaponu, a každému kroku dá verdikt |
| `rules/run.mjs` | obojí dohromady a tabulky |
| `rules/detections.mjs`, `rules/techniques.json` | odmítnou detekci bez hlavičky nebo s technikou, která v seznamu není |
| `tests/e2e.test.sh` | kontroly zjišťování, pipeline, auditu a pravidel, které při chybě skončí neúspěchem |

## Pravidla nad zaznamenaným během

Fáze 5 přehraje dva běhy, každý v nové laboratoři: simulovaného vetřelce a běžnou práci. Uchová, co weapon
zapsal do auditního logu, a vedle toho vlastní záznam laboratoře o tom, co se spustilo a kterým rodičem. Čtou je dvě
pravidla a každé pravidlo dostane u každého kroku jedno slovo: `seen` (vidělo), `missed` (přehlédlo), `not covered` (nepokrývá), `false alarm` (falešný poplach), nebo
`quiet` (mlčí) u běžné práce, která nic nevyvolala. Krok simulovaného vetřelce, který nepokrývá žádné pravidlo, je
uvedený jako mezera. Čtyři z kroků spouštějí tytéž recepty z weaponu a z terminálu, jednou pro každý
účel: pravidlo o rodiči oddělí oba volající, ale ne oba účely.

Laboratoř je umělá a kroky psali titíž autoři jako pravidla. Co čísla neukazují,
stojí u [měření](../docs/experiments/detection-rules/README.cs.md), které je opakuje v CI.

## Jak to odpovídá článku

- **Průzkum** (fáze 1–2) → PAPER §8.2, ATT&CK T1083.
- **Skládání** (fáze 3) → PAPER §8.3, pipeline po způsobu agenta, ATT&CK T1059.
- **Audit** (fáze 4) → PAPER §7.2, audit jako telemetrie.
- **Pravidla** (fáze 5, `detect/`) → PAPER §7.2, signál z rodičovského procesu a série záznamů `refused`.
- **F2** → PAPER §6 a §8.4. V tomto stromu je opravený, takže k předvedení obchvatu je potřeba
  sestavení z doby před opravou. Zdejší ukázka ho neobsahuje.

Laboratoř můžete kdykoli smazat: `just demo-clean`.
