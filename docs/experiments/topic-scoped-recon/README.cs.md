<!-- of: c57d066e -->
# Cíl a jeho překlepy: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [scoped-recon](../../../site/i18n/topics/scoped-recon.toml) ve třech částech:

- každý překlep v jednom znaku cíle (vynechaný, zdvojený nebo s následujícím prohozený znak, jiná číslice, tečka
  či lomítko místo něj) podle toho, co s ním brána udělá, pro čtyři dvojice cíle a zakázky;
- stejné překlepy v zakázce podle toho, co pak povolují;
- adresy, jejichž poslední část začíná nulou, čtené desítkově a osmičkově.

```sh
node docs/experiments/topic-scoped-recon/run.mjs
```

Všechny sítě jsou vyhrazené pro dokumentaci a nic se neodesílá. Skript čte cíl podle pravidla z
[egress.rs](../../../crates/weapon-core/src/egress.rs), které je v něm zapsané podruhé, a weapon nespouští.
Pravidlo ověřuje na případech `scope` v souboru [lab-vectors.json](../../../tests/lab-vectors.json), na které
odpovídají i testy v Rustu. Počty říkají, co se stát může, ne jak často se to stává. Každé číslo hledá
v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
