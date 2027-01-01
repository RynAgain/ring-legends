# Books and knowledge

In DF, books exist but are mostly flavour. In Ring Legends, knowledge is a simulated resource and books are how it moves.

Status: built in M6: Scriptorium and Bookcase, written and copied books with drift, Library zone and reading, reveal of places, folk languages and translation, book loss, and town and ruin libraries from worldgen. Not built: Arcane books.

Worldgen books are dated within the history: each falls in a random year from the later of its town's first record (a map also needs the mapped town standing) and the newest record it holds, up to the final year (for a ruin's library, up to the year the town fell: its books record nothing after it and map no town founded later), and sits in the history at that year. They have no author. Authored books are dated by when the colony writes them.

## Knowledge model

A `Knowledge` item is one of:

| Kind | Example | What it unlocks |
|---|---|---|
| Skill | "Advanced Masonry" | Faster skill gain, higher quality cap |
| History | "The Fall of Ash-Gate" | Reveals events, figures, sites and artifact locations on the map |
| Recipe | "Tempering Star-Iron" | New reactions or crafts |
| Arcane | "Third Circle of Embers" | Spells for one magic school (see 05) |
| Language | "Common to Old Deep-Tongue" | Lets readers use books in that language |
| Belief | "Tract of the Pale Order" | Shifts faith and faction opinion |

Each citizen has a set of known knowledge. The settlement's knowledge is the union of what its citizens know plus what its library holds.

## A book is an entity

```
Book {
  title,          // generated from contents + author
  author: FigureId,
  language,
  contents: Vec<KnowledgeRef>, // what it teaches or records
  quality,        // author skill + materials + scribe skill
  medium,         // scroll, codex, slab, rune-stone (durability vs cost)
  copy_of: Option<BookId>,     // copies can introduce errors
  history: Vec<EventId>,       // written, copied, stolen, burned...
}
```

## Lifecycle

1. **Writing.** A scholar with a knowledge item and a writing station makes an original book. History books need a source: the scholar's own memories, an interview with a witness, or another book.
2. **Copying.** Scribes copy books. A low-skill copy can **drift**: details change, which can mislead (a wrong artifact location). It is a small, emergent "unreliable chronicle" mechanic.
3. **Reading.** Reading takes time at a library seat. It grants knowledge or skill experience and fills the knowledge need.
4. **Translation.** Requires someone who knows both languages. Unlocks foreign and ancient books.
5. **Loss.** Fire, water, rot, theft and raids. If the only copy burns, that knowledge is gone from the world. The legends view marks it as lost.

### Keeper books

Keepers of The One (see 05) write often and unpredictably: rare arcane books, histories of what they have witnessed, and many banal ones about trivial subjects. Banal books are real items with near-zero knowledge value. They fill the knowledge need only a little, but collectors and historians value them as records of a Keeper's life.

## Libraries

A building type with shelves, reading seats and an optional scriptorium. Library value (count x quality x rarity) attracts visiting scholars, who can bring books, trade copies or stay.

Haulers carry loose books (on the ground, a bench, a stockpile or a library floor) to a bookcase in a Library zone with room, on any level they can reach. A bookcase holds 10, books on their way counted. With no library shelf free, a bookcase elsewhere takes them, then a stockpile, and they move on once a library shelf is free. A shelved book or one lying in a library never goes to a stockpile. A guild book left in a guildhall stays there.

## Readable text

Opening a book shows prose rendered from its `contents` through templates, in the author's voice (dry chronicle, boastful saga, fearful rumour). Lost or drifted details appear as they were written, not as the truth.

## Why this is fun

- History becomes a treasure hunt: books point to ruins and artifacts.
- Knowledge is fragile, so protecting the library matters.
- Your own settlement's history gets written by your scholars, then read by people in other civs.
