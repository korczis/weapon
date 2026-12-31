<!-- of: b916e59a -->
# Online stopa: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá dva příklady z článku
[online-presence-review](../../../site/i18n/services/online-presence-review.toml): kolik lidí odpovídá tomu,
co prozrazuje pět stránek pod jednou přezdívkou, a to pro každou skupinu stránek, kterou by šlo odstranit,
a s jakou pravděpodobností patří profil se jménem klienta opravdu jemu.

```sh
node docs/experiments/service-online-presence-review/run.mjs
```

Osoba, stránky i podíly jsou vymyšlené a nepopisují žádného klienta. Skript projde všechny skupiny stránek
za tří předpokladů a hledá nejmenší plán, který stačí. Přečte článek, hledá každé číslo v anglickém
i českém textu a skončí s kódem 1, když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
