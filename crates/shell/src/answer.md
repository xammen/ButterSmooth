Oui, et c'est même un cas classique : le **tri externe**. On découpe le fichier en morceaux qui tiennent en mémoire, on trie chaque morceau, puis on les fusionne en lisant une ligne à la fois dans chacun.

## En pratique

1. Lire environ **8 Go** à la fois, trier, puis écrire le morceau sur le disque.
2. Ouvrir tous les morceaux en même temps.
3. Prendre à chaque tour la plus petite ligne avec `heapq.merge`.

```python
import csv, heapq, tempfile
from itertools import islice

def trier(entree, sortie, cle=0, lignes=5_000_000):
    # Chaque morceau tient en mémoire
    with open(entree, newline="", encoding="utf-8") as f:
        lecteur = csv.reader(f)
        entete = next(lecteur)
        morceaux = []
        while bloc := list(islice(lecteur, lignes)):
            bloc.sort(key=lambda l: l[cle])
            morceaux.append(ecrire(bloc))
    fusionner(entete, morceaux, sortie, cle)
```

Prévoyez **autant de place libre** que la taille du fichier : les morceaux restent sur le disque jusqu'à la fin de la fusion.

### Si vous préférez ne rien écrire vous-même

| Outil | Mémoire | Durée pour 40 Go | À savoir |
|:--|--:|--:|:--|
| `sort` (GNU) | 4 Go | 25 min | Ne comprend pas les guillemets du CSV |
| DuckDB | 12 Go | 9 min | Lit le CSV sans rien convertir |
| SQLite | 2 Go | 1 h 10 | Pratique si vous interrogez souvent les données |

Je commencerais par [DuckDB](https://duckdb.org/docs/) : une seule ligne suffit, et il gère lui-même le débordement sur le disque.

```sql
COPY (SELECT * FROM 'releves.csv' ORDER BY date) TO 'trie.csv' (HEADER);
```

> Pour un tri par date, vérifiez d'abord que le format est bien `AAAA-MM-JJ`. Sinon, « 02/11 » passera avant « 15/03 ».

Voulez-vous que j'adapte le script à vos colonnes ?
