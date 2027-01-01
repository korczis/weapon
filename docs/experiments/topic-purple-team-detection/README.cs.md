<!-- of: 85824a3b -->
# Je pravidlo použitelné? Sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [purple-team-detection](../../../site/i18n/topics/purple-team-detection.toml):

- kolik poplachů denně pravidlo vyvolá, kolik je skutečných a jak se to změní s každým jeho číslem;
- kolik planých poplachů smí vyvolat, má-li být skutečná polovina;
- co získají shodou dva signály, které nesdílejí žádné omyly, některé, nebo všechny;
- jak často skromné pravidlo uvidí aspoň jedno z deseti spuštění.

```sh
node docs/experiments/topic-purple-team-detection/run.mjs
```

Všechny četnosti jsou předpoklad. Nejsou měřením a nic se nespouští. Skript také ověří, že laboratoř na stránce
má stejné názvy jako [sonda](../../../demo/detect/weapon-lotl.bt).

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
