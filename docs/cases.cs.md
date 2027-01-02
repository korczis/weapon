<!-- of: dbb91ba5 -->
# Případy: od podkladů ke zprávě

*[English](cases.md)*

Případ drží, co klient předal, co se o tom tvrdí, kdo to posoudil a co se pořád neví. Na jeho konci je zpráva,
která u každého výroku uvádí zdroj. Proč je postavený právě takhle, vysvětluje
[ADR 0018](adr/0018-a-case-is-a-journal-beside-the-log.md), a jak ho doložit někomu dalšímu,
[ADR 0023](adr/0023-an-export-is-verified-without-weapon.md). Pro obrazy disků a záznamy provozu to popisuje [ADR 0025](adr/0025-an-image-is-taken-over-and-copied-when-whole.md).

```sh
weapon case open "Constructed threat" --question "What was sent?" --client "Example Ltd" --service extortion --synthetic
weapon case add CASE mail.eml --source "the client" --media message/rfc822
weapon case read CASE a1 mail                      # z hlaviček, textu a příloh vzniknou a2, a3, …
weapon case source CASE "a company register" "company 00000000" unavailable --at 2026-12-31 --by "an analyst"
weapon case text CASE a3                           # každý řádek s místem pro citaci
weapon case state CASE decision "One mail with a deadline" --by "an analyst" --fact result=decided --supports a3#L1
weapon case review CASE d1 confirmed --by "a reviewer" --why "The mail says so"
weapon case show CASE                              # co obsahuje a co mu ještě chybí
weapon case report CASE --language cs --keep --to out
```

`CASE` zastupuje id, které vypíše první příkaz. Totéž jde přes HTTP, MCP i Rhai: kromě poslední volby je každý řádek
jedna z operací ve [`federation.md`](federation.cs.md).

## Co případ obsahuje

**Podklad** je soubor tak, jak přišel, uložený pod svým SHA-256. Když týž soubor předáte dvakrát pod stejným názvem a od stejného zdroje, zůstane jeden. Co z něj weapon přečte, je
další podklad, který uvádí běh, z něhož vznikl. Originál se nikdy nezmění.

**Výrok** má druh a ten říká, které údaje potřebuje a zda musí citovat místo. `a3` je podklad, `a3#L4-7` jeho čtvrtý až
sedmý řádek a `a3#P2` strana. Místo, které neexistuje, weapon odmítne.

<!-- derived:kinds-cs -->
| Druh | První id | Musí citovat | Musí říct | Může říct |
| --- | --- | --- | --- | --- |
| `observation` | `o1` | ano |  | `at`, `valid_from`, `valid_to` |
| `event` | `t1` | ano | `at` | `source_id`, `actor`, `does`, `object`, `reach` |
| `entity` | `e1` | ano | `type` | `identifier`, `scheme`, `jurisdiction`, `owner`, `valid_from`, `valid_to` |
| `relation` | `r1` | ano | `from`, `to`, `relation`, `standing`, `basis` | `impact`, `valid_from`, `valid_to` |
| `claim` | `c1` | ano | `standing` | `at`, `valid_from`, `valid_to` |
| `hypothesis` | `h1` | ne |  | `instead_of` |
| `requirement` | `q1` | ne | `code` | `catalogue` |
| `assessment` | `s1` | ne | `of`, `result` |  |
| `finding` | `f1` | ano |  | `about`, `impact` |
| `question` | `u1` | ne |  | `ask` |
| `recommendation` | `n1` | ne | `because` |  |
| `decision` | `d1` | ano | `result` |  |
| `action` | `m1` | ne | `owner` | `because`, `due`, `measure`, `system`, `device`, `device_name`, `keeps`, `pid`, `started`, `sha256`, `before`, `touches` |
<!-- /derived -->

**Revize** říká, kdo výrok posoudil a proč. Co bylo potvrzeno nebo odmítnuto, takové zůstane; oprava je nový výrok, který uvádí ten
starý. Vztah, který se opírá jen o stejné jméno, adresu, zemi nebo doménu, zůstává kandidátem, protože ty mívají společné i cizí
lidé. Opatření jde od revize přes autorizaci k provedení a ověření a poslední dva kroky potřebují místo, které je dokládá.

**Běh** říká, co čtečka udělala a jak skončila. Během je i zdroj, kterého se někdo ptal, třeba rejstřík: `weapon case source` uloží, kdo
se ho ptal a na co a jak odpověděl, i když neodpověděl. weapon se tu nikoho neptá a odpověď neviděl, takže úplný výsledek
potřebuje podklad, který ji obsahuje.

**Odpověď programu nebo připojeného serveru** se do případu uloží celá. `weapon case gather` spustí `call` nebo `lookup` a odpověď
uloží jako podklad i s během, vstupem a kontraktem serveru, který tehdy platil. weapon neumí říct, jestli je odpověď
úplná, takže je takový běh `partial`. Když běh selže, uloží se jako běh bez odpovědi.

## Kdo to udělal

Jména za `--by` někdo jen napsal. `[[principal]]` v konfiguraci má vlastní token. Co s ním přijde, zapíše se do auditního logu i do případu
pod jeho `id`, ať je napsané jméno jakékoli: přes HTTP jako bearer token, v příkazové řádce a pro `weapon mcp` v proměnné
`WEAPON_TOKEN`. U každé revize stojí, jak se má k autorovi výroku:

| `eyes` | Co znamená |
| --- | --- |
| `two` | dva lidé a oba prokázali, kdo jsou |
| `same` | obojí udělal jeden člověk, nebo jednu část jeho agent |
| `unknown` | aspoň jeden z nich neprokázal, kdo je |

`until` říká, kdy oprávnění končí. Od té chvíle token nic neotevře a relace, která s ním začala, už nic nespustí. Oprávnění agenta končí
s oprávněním jeho člověka.

Token říká, kdo ho drží. Jiná práva než lokální token nikomu nedává.

## Od případu k někomu dalšímu

```sh
weapon case gather CASE lookup '{"tool":"whois","target":"example.com"}'
weapon case handle CASE verified --by "an analyst" --why "Before the export"
weapon case export CASE --by "an analyst" --why "The client asked for the evidence"
weapon case handle CASE handed_over --by "an analyst" --to "Example Ltd" --why "By hand"
weapon case witness CASE --signed receipt.txt      # podpis leží v receipt.txt.sig
weapon case handle CASE receipt_confirmed --by "an analyst" --of k3 --why "The receipt is signed"
weapon case show CASE custody                      # celá cesta podkladů a u každého kroku, kdo ho zapsal
```

**Export** je složka uvnitř případu a odpověď uvádí její cestu. Obsahuje journal, originály, prohlášení svědků a návod, jak ji ověřit. Odpověď
drží zvlášť tři věci: že se export zapsal, co řekl který svědek a jak dopadla kontrola složky. Co vynechá `--leave-out a1=reason`, je v exportu
uvedené i s důvodem a takový export se nikdy neoznačí za úplný.

**Svědek** má klíč, který weapon nemá, nejlépe na stroji, který provozovatel weaponu neovládá. Dozví se id případu, počet řádků a hash
posledního z nich, a nic z obsahu. Takovým svědkem je `weapon-verify witness`: pamatuje si, co podepsal, a odmítne případ, který se zkrátil nebo má jiný poslední řádek.
`weapon case show` říká, po který řádek někdo případ potvrzuje. Když svědek neodpoví, dozvíte se to a export se přesto zapíše.

**Příjemce** potřebuje údaj, který k němu přišel jinou cestou než složka: hash posledního řádku, nebo veřejné klíče svědků.

```sh
cargo install --locked --path crates/weapon-verify
weapon-verify FOLDER --head HASH --signers FILE
```

Program skončí kódem 0, když vše sedí a je to potvrzené zvenčí, kódem 10, když je něco porušené, a kódem 12, když to nejde poznat.
Bez údaje zvenčí to poznat nejde, protože k sobě sedí i části složky, kterou někdo celou vyrobil znovu. Je to samostatný crate, který nepřebírá žádný kód od
toho, co exporty zapisuje, a `README.txt` ve složce popisuje totéž jen se `shasum` a `ssh-keygen`. `weapon-verify statement FOLDER --by NAME` vypíše
text, jehož podpisem příjemce potvrdí převzetí.

## Jak běh končí

Návratový kód programu nestačí: rejstřík, který neodpověděl, a rejstřík bez záznamu mohou skončit stejně. Jen úplný výsledek smí
znamenat „nic tam není“, a několik běhů je dohromady úplných, jen když je úplný každý z nich. Zpráva to říká o všech dotázaných zdrojích; u zdroje, kterého se někdo ptal na totéž znovu, platí poslední
odpověď.

<!-- derived:outcomes-cs -->
| Výsledek | Úplný | Co říká |
| --- | --- | --- |
| `found` | ano | dokončeno s výsledky |
| `nothing_found` | ano | dokončeno, v uvedeném rozsahu není odpovídající záznam |
| `partial` | ne | jen část výsledku |
| `unavailable` | ne | zdroj neodpověděl |
| `denied` | ne | zdroj odmítl přístup |
| `invalid_input` | ne | vstup byl odmítnut |
| `limit_exceeded` | ne | byl překročen limit |
| `cancelled` | ne | zrušeno |
| `contract_failed` | ne | odpověď se nepodařilo přečíst |
| `dependency_missing` | ne | chybí program, který potřebuje |
| `not_verified_live` | ne | nikdo to neověřil na živém zdroji |
<!-- /derived -->

## Služby, podle kterých může postupovat

Služba je soubor se svými kroky, výstupem a mezemi. Případ si drží verzi, se kterou byl založen. Na konci je, když nezbývá žádný krok a
rozhodnutí je potvrzené, nebo když potvrzené rozhodnutí říká, že otázku rozhodnout nelze, a případ uvádí, co se neví.

<!-- derived:services-cs -->
| Služba | Otázka | Co klient dostane | Meze |
| --- | --- | --- | --- |
| `company-before-signing` | Kdo je druhá strana, kdo za ni jedná a co mluví proti podpisu? | Spis se zdrojem každého tvrzení, s rozpory a mezerami | Rejstřík ukazuje, co do něj bylo zapsáno, ne co je pravda. Shoda jména není totožnost. |
| `own-exposure` | Které klientovy věci jsou dostupné z internetu a kdo za ně odpovídá? | Soupis s odpovědnými lidmi, nálezy a opatřeními | Pokrývá předaný soupis. Co v něm chybí, chybí i tady. |
| `compliance-evidence` | Které požadavky podklady dokládají a které ne? | Tabulka požadavků s podklady, rozpory a mezerami | Dokument ukazuje, co bylo zapsáno, ne že se to děje. Soulad se zákonem posuzuje právník. |
| `reputation` | Co se o klientovi veřejně říká, odkud to pochází a je to pravda? | Časová osa tvrzení s prvním zdrojem a posouzením | Převzatý text není druhý zdroj. Hledání nikdy nenajde vše, co vyšlo. |
| `critical-supplier` | Co se zastaví, když dodavatel vypadne, a co ho nahradí? | Mapa závislostí s dopadem, náhradou a otevřenými úkoly | Smlouva ukazuje, co bylo sjednáno, ne že náhrada funguje. To ukáže jen zkouška. |
| `taken-over-account` | Používal účet někdo jiný, od kdy, a má ho klient zase pod kontrolou? | Časová osa, opatření a doklad o obnovení účtu | Účet není člověk ani zařízení. Co export nepokrývá, se stát mohlo. |
| `suspected-leak` | Odešla data, nebo je jen bylo možné přečíst? | Závěr, který odlišuje dostupnost, otevření a přenos, i s jinými vysvětleními | Otevřený soubor nedokazuje přenos. Chybějící záznam nedokazuje, že se nic nestalo. |
| `extortion` | Co přesně přišlo, kdy a odkud, a co se předá policii? | Balíček s originály, časovou osou a přesnými identifikátory k revizi | Odesílatele lze zfalšovat. Balíček říká, co přišlo, ne kdo to napsal. |
| `recovery` | Co bylo obnoveno, co ověřeno a co ne? | Stav obnovy s částmi, které obnovené nebo ověřené nejsou | Záloha, kterou nikdo neobnovil, není ověřená. Zápis v tomto spisu nic neobnovuje. |
| `before-marriage` | Jaké dluhy, závazky a majetek si každý z dvojice přináší do manželství a co se neví? | Jedna zpráva pro oba s odpovědí každého registru o každém z nich, s rozpory a mezerami | Registr ukazuje, co do něj bylo zapsáno. Půjčka mezi přáteli není v žádném. O povaze člověka prověrka nevypovídá. |
<!-- /derived -->

Každá služba má v [`scenarios`](../crates/weapon-cases/scenarios) jeden vymyšlený případ: podklady, co se o nich tvrdí, kdo to
posuzuje a jak to má skončit. [Test](../crates/weapon-core/tests/scenarios.rs) projde každý z nich od prvního dokumentu po report,
anglicky i česky. Dva z deseti končí odpovědí, že podklady rozhodnout nedovolují.

### Registry služby

Služba může jmenovat registry a další zdroje, kterých se ptá. `before-marriage` to dělá, protože její odpověď je jen tak dobrá jako
zdroje za ní. Případ pak u každého registru říká, na kolik lidí byl dotázán a co odpověděl, a registr, na který se
nikdo nezeptal, nechá případ otevřený. Mlčení se počítá za dotaz a zpráva ho uvede jako mlčení. Pořadí vyplývá z toho, co odpověď
přinese: datum narození, číslo podnikatele, spisovou značku.

weapon se žádného z těchto registrů neptá. Dělá to člověk a odpověď zapíše operací `source` pod jménem registru nebo jeho
id. Odpověď z `criminal` případ odmítne: ten výpis si ti dva ukážou navzájem a žádný případ ho neukládá.

<!-- derived:registers-cs -->
| Registr | Kdo dostane odpověď | Ukazuje | Neukazuje | Navazuje na |
| --- | --- | --- | --- | --- |
| `population` [Registr obyvatel](https://portal.gov.cz/sluzby-vs/S1993) | jen dotyčný | Jméno, datum narození, adresu a rodinný stav. Podle nich se ptáme ostatních registrů. | Nic o penězích ani o majetku. |  |
| `insolvency` [Insolvenční rejstřík](https://isir.justice.cz/isir/common/index.do) | kdokoli | Insolvenční řízení zahájená od roku 2008 včetně oddlužení, i s jejich spisy. | Dlužníky vyškrtnuté po lhůtě, kterou určuje zákon, a dluhy bez řízení. | `population` |
| `enforcement` [Centrální evidence exekucí](https://www.ceecr.cz/) | kdokoli | Pravomocné a dosud neskončené exekuce vedené soudními exekutory. | Výkon rozhodnutí vedený soudy, finančními úřady, obcemi a zdravotními pojišťovnami a vše, co skončilo před více než 15 dny. | `population` |
| `bank-credit` [Bankovní registr klientských informací (BRKI)](https://www.kolikmam.cz/) | jen dotyčný | Úvěry, karty a kontokorenty u bank a to, jak se splácejí. | Věřitele, kteří do něj nehlásí, a půjčky mezi lidmi. |  |
| `other-credit` [Nebankovní registr klientských informací (NRKI)](https://www.cncb.cz/) | jen dotyčný | Leasing, splátkový prodej a úvěry nebankovních společností, které do něj hlásí. | Věřitele, kteří do něj nehlásí. |  |
| `arrears` [Registry SOLUS](https://www.solus.cz/rady/vypis-z-registru/) | jen dotyčný | Nesplacené závazky, které nahlásili členové sdružení. | Věřitele, kteří členy nejsou. |  |
| `accounts` Výpisy z vlastních účtů | jen dotyčný | Pravidelné platby, které žádný registr nevysvětluje, třeba splátky soukromému věřiteli. | Hotovost a účet, o kterém se člověk nezmíní. | `bank-credit`, `other-credit`, `arrears` |
| `land` [Katastr nemovitostí](https://www.cuzk.gov.cz/Katastr-nemovitosti/Poskytovani-udaju-z-KN/Poskytovani-udaju-z-KN.aspx) | jen dotyčný | Domy, byty a pozemky v celé zemi, se zástavami, věcnými břemeny a probíhajícími změnami. | Jejich cenu, nemovitosti v cizině a družstevní byt, který je podílem, ne vlastnictvím. | `population` |
| `vehicles` [Registr silničních vozidel](https://portal.gov.cz/informace/udaje-z-registru-silnicnich-vozidel-na-portalu-obcana-INF-281) | jen dotyčný | Vozidla, která člověk nyní vlastní nebo provozuje. | Zda jsou splacená. |  |
| `companies` [Obchodní a další veřejné rejstříky](https://or.justice.cz/ias/ui/rejstrik) | kdokoli | Funkce a podíly ve firmách, spolcích a nadacích, i minulé, a založené účetní závěrky. | Ručení, které člověk převzal za dluhy firmy. | `population` |
| `owners` [Evidence skutečných majitelů](https://esm.justice.cz/) | jen dotyčný | Komu firma nakonec patří. | Cizím lidem vše: od 17. prosince 2025 je evidence veřejnosti nepřístupná. | `companies` |
| `trades` [Živnostenský rejstřík](https://rzp.gov.cz/) | kdokoli | Živnosti, současné i ukončené, s identifikačním číslem. | Příjmy a dluhy z podnikání. | `population` |
| `tax` [Finanční úřad: stav osobního daňového účtu](https://portal.gov.cz/sluzby-vs/S39071) | jen dotyčný | Nedoplatky a přeplatky na daních. | Daň, která bude teprve doměřena. | `trades` |
| `insurance` [Sociální správa a zdravotní pojišťovna](https://www.cssz.cz/) | jen dotyčný | Nedoplatky na pojistném, nejčastěji u živnostníků. | Období, která zatím nikdo nezkontroloval. | `trades` |
| `vat` [Registr plátců DPH](https://adisspr.mfcr.cz/) | kdokoli | Zda finanční správa podnikatele označila za nespolehlivého. | Důvod a částku. | `companies`, `trades` |
| `pledges` [Rejstřík zástav](https://www.nkcr.cz/sluzby/overovani-a-vypisy-z-rejstriku/vyhledavani-v-rejstricich-a-kontaktni-misto-czech-point) | kdokoli | Zástavy zapsané notáři, například na závodu nebo na věcech. | Zástavy nemovitostí, ty jsou v katastru. | `population`, `companies` |
| `regimes` [Seznam listin o manželském majetkovém režimu](https://portal.gov.cz/sluzby-vs/S8614) | kdokoli | Zda majetkový režim změnila smlouva nebo rozsudek, například v dřívějším manželství. | Text smlouvy a smlouvy, které zapsané nejsou. | `population` |
| `declaration` Písemné prohlášení každého z dvojice | jen dotyčný | Co v žádném registru není: půjčky mezi lidmi, ručení, výživné. | Co člověk vynechá. Porovnáváme ho se všemi ostatními odpověďmi. | `accounts` |
| `courts` [Soudní řízení (infoSoud)](https://infosoud.gov.cz/) | kdokoli | Jak daleko je známé řízení. | Řízení, jejichž spisovou značku nám nikdo nedal. | `insolvency`, `enforcement`, `declaration` |
| `criminal` [Rejstřík trestů](https://portal.gov.cz/sluzby-vs/S8893) | ukážou si ho navzájem | Nezahlazená odsouzení. Výpis si ti dva ukážou navzájem, pokud chtějí. | K nám se nedostane: údaje o odsouzeních smí podle zákona zpracovávat málokdo a případ je odmítne. |  |
<!-- /derived -->

## Co weapon přečte

`mail` rozdělí zprávu na hlavičky, text a přílohy. `table` čte CSV s řádkem názvů. Čtečky auditních exportů jsou
v [`exports.toml`](../crates/weapon-cases/exports.toml), každá se jménem, podobou a adresou popisu. Tyto soubory čte weapon sám a žádné
služby se neptá. Řádek, který přečíst nešel, udělá z běhu částečný a odpověď řekne, kolik takových bylo. S volbou `events` se nejstarší
nalezené události zapíšou i na časovou osu.

### PDF, dokument Wordu, webová stránka nebo obrázek

Ty čte program na vašem stroji. weapon mu předá obsah a převezme text. Program nedostane cestu k souboru, kromě
obrazů disku a záznamů provozu níže, ani žádný váš argument, nemůže do žádného souboru nic zapsat a po 60 sekundách nebo 16 MiB se zastaví. Proč a co se tím neomezí, uvádí
[ADR 0021](adr/0021-a-document-is-read-by-a-program-that-gets-no-path.md).

<!-- derived:documents-cs -->
| Čtečka | Program | Jak se volá |
| --- | --- | --- |
| `metadata` | [exiftool](https://exiftool.org/exiftool_pod.html) | `exiftool -config '' -json -G1 --System:all -` |
| `pdf` | [pdftotext](https://poppler.freedesktop.org/) | `pdftotext -layout -enc UTF-8 - -` |
| `ocr` | [tesseract](https://tesseract-ocr.github.io/tessdoc/) | `tesseract stdin stdout -l eng` |
| `ocr_czech` | [tesseract](https://tesseract-ocr.github.io/tessdoc/) | `tesseract stdin stdout -l ces+eng` |
| `docx` | [pandoc](https://pandoc.org/MANUAL.html) | `pandoc +RTS -M512M -RTS --sandbox -f docx -t plain --wrap=none` |
| `odt` | [pandoc](https://pandoc.org/MANUAL.html) | `pandoc +RTS -M512M -RTS --sandbox -f odt -t plain --wrap=none` |
| `html` | [pandoc](https://pandoc.org/MANUAL.html) | `pandoc +RTS -M512M -RTS --sandbox -f html -t plain --wrap=none` |
| `image` | [ewfverify](https://github.com/libyal/libewf) | `ewfverify -q -d sha256 image.E01` |
| `recording` | [capinfos](https://www.wireshark.org/docs/man-pages/capinfos.html) | `capinfos -M -A recording` |
| `copy` | [ewfexport](https://github.com/libyal/libewf) | `ewfexport -q -u -f raw -t - image.E01` |
<!-- /derived -->

```sh
weapon case read CASE a4 pdf                       # text po stránkách: cituje se jako a5#P2
weapon case read CASE a4 metadata                  # co soubor uvádí sám o sobě
weapon providers                                   # které z programů jsou tu nainstalované
```

- Když chybí program nebo jazyková data Tesseractu, běh skončí jako `dependency_missing`. `weapon providers` hledá
  jen programy, jazyková data ne. Všechno nainstaluje
  `brew install exiftool poppler tesseract tesseract-lang pandoc` nebo
  `apt-get install libimage-exiftool-perl poppler-utils tesseract-ocr tesseract-ocr-ces pandoc`.
- Stránka PDF bez textu může být sken, odpověď je proto neúplná a uvádí, které stránky to jsou,
  nejvýš dvacet, nebo že se nenašel žádný text. Vyexportujte ji jako PNG,
  JPEG nebo TIFF, předejte ji a přečtěte čtečkou `ocr` nebo `ocr_czech`.
- Rozpoznaný text může být chybný. Než ho budete citovat, porovnejte ho s obrázkem.
- Metadata říkají, co do souboru někdo nebo nějaký program zapsal. Původ ani čas nedokazují.
- Běh si pamatuje verzi programu i celý příkaz, takže volání může zopakovat někdo jiný.
  Neuvádí, jaká jazyková data Tesseract použil, a s jinými může vyjít jiný text.
- `lookups` v konfiguraci určuje, kolik programů smí každý proces weaponu spustit naráz, a to i s těmi, které spouští
  `weapon lookup`. Při `0` neběží žádný a tyto čtečky weapon odmítne.

### Obraz disku nebo záznam síťového provozu

weapon žádný obraz nepořizuje a provoz nezaznamenává. Převezme, co pořídil někdo jiný, nechá to zkontrolovat osvědčeným programem a vytvoří pracovní kopii.

```sh
weapon case take CASE disk.E01 --kind physical_image --source "the client" --by "an analyst" \
    --range "sectors 0 to 8191" --read-errors none --write-protection "a write blocker" \
    --reference HASH --reference-from "the signed protocol"
weapon case read CASE a2 image                     # je obraz celý a odpovídá tomu hashi
weapon case copy CASE a2 --by "an analyst" --why "To look for a mail"
weapon case take CASE traffic.pcapng --kind live_collection --source "the client" --by "an analyst" \
    --range "the interface of the mail server" --consistency "recorded while the server worked"
weapon case read CASE a5 recording                 # období, počet paketů a co se ztratilo
```

Soubory pocházejí z jediné složky, kterou v konfiguraci uvádí `intake`; bez ní weapon nepřevezme nic. Volající zadá jen název souboru v ní. Cestu, odkaz
i složku weapon odmítne, stejně jako příjmovou složku uvnitř stromu, který zkoumá. Jedno převzetí má nejvýš 1 TiB a na disku nechá volný 1 GiB.
Obrazy ve formátu EnCase mívají víc částí, `.E01`, `.E02` a tak dál. Zadejte první a weapon vezme i ostatní. Chybějící část pojmenuje a
takový obraz pak neověří ani nezkopíruje.

**Jak obraz vznikl, říká člověk.** weapon to ze souboru nevyčte, protože program do něj zapíše, co se mu zadalo. Co je potřeba uvést, záleží na
druhu, a odpovědí je i „není známo“. Co nikdo neuvedl, stojí tak i v záznamu a ve zprávě.

<!-- derived:acquisitions-cs -->
| Druh | Co to je | Musí uvést | Co neukáže |
| --- | --- | --- | --- |
| `physical_image` | obraz celého média | `range`, `read_errors`, `write_protection` | Obsahuje to, co médium při čtení vydalo. Co stálo v nečitelném sektoru, v něm není, a šifrované médium zůstává zašifrované. |
| `logical_export` | export vybraných dat | `range`, `consistency` | Obsahuje to, co někdo vybral. Smazané soubory, volné místo a to, co vynechal exportující program, v něm nejsou. |
| `snapshot` | snapshot | `range`, `consistency` | Obsahuje to, co měl systém v tu chvíli zapsané. Co bylo jen v paměti, v něm není, a databáze v něm může být nedokončená. |
| `live_collection` | sběr z běžícího systému | `range`, `consistency` | Systém běžel dál a samotný sběr ho změnil. Jeho části pocházejí z různých okamžiků a nikdo ho nezopakuje. |
| `handed_over` | předáno, pořídil někdo jiný |  | Nikdo v tomto případu neviděl, jak vznikl. Co se o tom říká, je slovo toho, kdo ho předal. |
<!-- /derived -->

Od okamžiku v `vouched_from` weapon ručí za to, že se bajty nezměnily. O době předtím neříká nic.

- **Ověřený** znamená, že `ewfverify` přečetl obraz až do konce a vyšel mu hash, který je v obrazu uložený. Kdo obraz změní, může do něj uložit i nový hash.
  Odpověď proto říká, že obraz souhlasí jen sám se sebou, dokud `--reference` nedodá hash, který přišel jinou cestou. Výsledek se bere z toho, co program
  vypsal: celý, poškozený i s uvedením sektorů, useknutý, není to obraz, nebo to nejde určit. Návratový kód je u většiny z nich stejný.
- **Pracovní kopie** obrazu je jeho obsah, který zapíše `ewfexport`. Jméno dostane, jen když má tentýž hash, jaký vyšel při ověření. Když program někdo zastaví
  nebo selže, nezůstane z ní nic. Každý jiný soubor se zkopíruje, jak je. Kopie leží ve složce pojmenované po auditním logu s `.copies` na konci a případ
  uvádí, že vznikla. weapon ji nemaže: `weapon case forget` vypíše kopie, které ještě existují.
- **Záznam provozu** spočítá `capinfos`. Ztráty se znají, jen když je záznam sám uvádí, což umí pcapng; jinak odpověď řekne, že se neznají. Pakety uložené jen
  do určité délky dělají výsledek neúplným.
- Tyto programy dostanou kopii ve vlastní složce, nikdy soubor případu. Obraz smí trvat dvanáct hodin, záznam jednu. Na disku musí být místo na dva takové obrazy
  a na obsah.
- Nainstaluje je `brew install libewf wireshark` nebo `apt-get install ewf-tools wireshark-common`.
- Jiné podoby obrazů, třeba prostou kopii nebo AFF4, weapon uloží a zkopíruje jako soubor. U prosté kopie `--reference` hned porovná SHA-256. Zašifrované
  médium zůstane zašifrované: otevřít ho weapon neumí.

## Zásah na zařízení

Opatření může být i takové, které weapon odešle do systému, jímž klient spravuje svá zařízení: odpojí zařízení, znovu ho připojí, nebo ukončí jeden
proces. Prvním takovým systémem je Microsoft Defender for Endpoint. Vyzkoušené je to jen proti simulovanému systému, proto začněte na zařízení, které k tomu vyhradíte.

```sh
weapon case state CASE action "Cut desk-1 off" --by "an analyst" --fact "owner=the client" --fact measure=isolate \
    --fact system=edr --fact device=ID --fact device_name=desk-1.example.com --fact keeps=management_only \
    --fact before=collected_first --fact "touches=open connections"
weapon case review CASE m1 reviewed --by "an analyst" --why "The id is from the console of the system"
WEAPON_TOKEN=$TOKEN_OF_CLIENT weapon case review CASE m1 authorized --by "the client" --why "It sends data out"
WEAPON_TOKEN=$TOKEN_OF_ANALYST weapon case measure CASE m1 --device desk-1.example.com --by "an analyst" --why "Agreed by phone"
weapon case measure-state CASE o1        # ptejte se, dokud neodpoví confirmed; `answer` uvádí podklad, tady a2
WEAPON_TOKEN=$TOKEN_OF_ANALYST weapon case review CASE m1 performed --by "an analyst" --why "The system confirms it" --supports a2
```

`ID` je id zařízení v Defenderu, čtyřicet znaků 0-9 a a-f. Oba lidé mají v konfiguraci `[[principal]]` druhu `person` a `edr` je `name` správcovského
systému v `[[manager]]`, který dovoluje `isolate`.

- **Podílejí se dva lidé**, každý s vlastním tokenem: jeden zásah autorizuje, druhý ho spustí. Skript, flow ani asistent ho nemohou autorizovat, spustit ani uzavřít,
  jen navrhnout. Kdo má token člověka, platí za něj.
- **Autorizace platí 24 hodin**, a ne déle, než říká `due` opatření. Potom opatření navrhněte znovu.
- **Před odesláním** weapon porovná id a název zařízení s tím, co říká systém. Odmítne, dokud systém na tomtéž zařízení pracuje na jiném zásahu, a také dokud je totéž otevřené v jiném případu.
- **Pokyn se nejdřív zapíše do případu.** I po ztracené odpovědi tak zůstane stopa: pokyn je pak `not_known` a totéž se neodešle znovu, dokud systém neřekne,
  že zásah selhal, nebo ho nemá v seznamu. Když čekání vzdal sám systém, zůstane pokyn `not_known`: podívejte se na zařízení.
- **Pokyn, o kterém už systém nic neřekne, uzavře člověk.** Podívá se na zařízení, přidá do případu podklad, který jeho stav ukazuje, a posoudí opatření
  jako `performed` nebo `cancelled` s tímto místem v `--supports`. Potom jde autorizovat nové opatření.
- **Dokud nikdo neví, jak pokyn dopadl**, případ nejde smazat. Dokud některý případ ve složce nejde přečíst, žádný zásah se
  neodešle a odmítnutí ten případ jmenuje. Podívejte se do jeho složky, a pokud je poškozená, přesuňte ji mimo ostatní.

| Stav pokynu | Co říká | Odeslat znovu |
| --- | --- | --- |
| `not_known` | žádná odpověď, která by to rozhodla; zásah mohl proběhnout | ne |
| `accepted` | systém ho převzal a nic není potvrzeno | ne |
| `confirmed` | systém říká, že je hotovo | ne |
| `failed` | systém ho odmítl, nebyl dostupný, nebo říká, že zásah selhal či byl zrušen | ano |
| `absent` | ani po deseti minutách není v úplném seznamu systému | ano |

- **Co systém o zásahu řekne**, uloží se jako podklad; z odmítnutí se zapíše jen jeho kód. Člověk tento podklad cituje, když zapisuje, že opatření bylo provedeno. Jestli je zařízení opravdu odpojené, ověřte ještě jinou cestou.
- **Proces** určuje číslo, čas spuštění na milisekundy i s časovým pásmem a SHA-256 programu malými písmeny, protože Windows číslo ukončeného procesu přidělí dalšímu. Správce nahraje
  `scripts/defender/weapon-end-process.ps1` do knihovny systému. Skript všechny tři údaje porovná přímo na zařízení a ukončí právě ten proces, nebo žádný.
  Musí tam být zapnuté živé reakce (live response) a skript buď podepsaný klientem, nebo povolené nepodepsané skripty.
- **`[[manager]]`** ve `weapon.example.toml` pojmenuje systém a zásahy, se kterými klient souhlasil. Bez této položky se nikdy nic neodešle.

Důvody jsou v [ADR 0028](adr/0028-a-measure-is-sent-once-and-by-a-second-person.md).

## Kde leží a kdo ho přečte

Složka se jmenuje po auditním logu a má za jménem `.cases`, bez nastavení tedy `.weapon/audit.jsonl.cases`. Vstoupit do ní smí jen váš účet.
Každý případ v ní má vlastní složku s journalem a originály. Každý řádek journalu obsahuje hash toho předchozího.

- Kdo nemá `[[principal]]`, zůstává bezejmenný: jméno toho, kdo posuzoval, je pak jen to, co volající napsal.
- Kdo má lokální token nebo váš účet, přečte každý případ. Klienti, kteří se nesmějí potkat, dostanou každý vlastní
  konfiguraci s vlastním auditním logem.
- weapon soubory nešifruje.
- Auditní log obsahuje id případu, hashe toho, co přibylo, a údaj, který program četl který podklad, a žádný
  text klienta.
- Známé podoby tajných údajů, jako jsou klíče, tokeny a heslo za svým názvem, se v každé odpovědi i zprávě nahradí. V originálu zůstanou, a tedy i v
  exportu, který obsahuje journal a originály beze změny. Podoba, kterou weapon nezná, projde, proto zprávu před předáním přečtěte.
- `keep_days` říká, kdy chce klient případ smazat. weapon ukáže, že nastal čas, a sám nic nesmaže.
  `weapon case forget` smaže složku; v záloze může zůstat.

## V prohlížeči

Pohled **Případy** na stránce `/console` pracuje s případy serveru, ze kterého pochází. Vypíše je s tím, co každému ještě chybí, a jeden ukáže po částech:

- **Přehled**: kroky jeho služby, hotové i chybějící, a co je ještě otevřené.
- **Tvrzení**: každé se svými údaji, místy, revizemi a s tím, co ho opravuje. Nové se píše ve formuláři, který se ptá jen na údaje svého
  druhu, a revize nabízí jen stavy, které smějí následovat. Autorizovaný zásah se odesílá odtud a jeho pokyny jsou vypsané pod ním.
- **Časová osa** a **Vztahy**: události v pořadí a entity jako graf. Čára v něm je plná, když vztah uvádí zdroj, čárkovaná, když je
  odvozený, a tečkovaná, když je to jen kandidát.
- **Podklady**: co klient předal a co z toho vzniklo. Vyberete soubor, nebo napíšete text; jeden požadavek unese jen malý soubor a
  větší soubor předáte přes `weapon case add` nebo z příjmové složky formulářem pro obrazy a záznamy. Vznikne tu i pracovní kopie. Citace se otevře na svém řádku a u každého řádku je vidět, která tvrzení ho citují.
- **Běhy a zdroje**: jak každý skončil a co říkají všechny zdroje dohromady.
- **Předávání a export**: co se s podklady stalo, kdo to zapsal a kdo se prokázal tokenem, a po který řádek případ potvrdil někdo
  zvenku. Odtud se zapíše předání, požádá svědek, vloží se, co podepsal příjemce, a případ se exportuje. Odpověď rozlišuje svědky,
  export a jeho ověření.
- **Zpráva**: jak zní teď, ke stažení s manifestem nebo k uložení do případu.

Adresa jmenuje případ, část i místo, takže odkaz vede na tentýž řádek. Na každou změnu se stránka zeptá dvakrát.
Je to klient operací uvedených výše a nic, co odmítnou, neumí. Veřejný web takový pohled nemá, protože žádný případ nedrží.

## Co neposuzuje

Neříká, zda je dokument pravý, výrok pravdivý nebo revize pečlivá. Řetěz journalu prozradí změnu jen tomu, kdo si jeho poslední
hash poznamenal jinde, třeba ze zprávy, nebo kdo má klíč svědka. Co se stalo před prvním řádkem a co nikdo nezapsal, neví ani svědek.
Token a klíč říkají, kdo je drží. Ukradený mluví za svého majitele.
