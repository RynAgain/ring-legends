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
5. **Loss.** Fire, long soaking (see below), rot, theft and raids. If the only copy burns, that knowledge is gone from the world. The legends view marks it as lost.

### Keeper books

Keepers of the First Star (see 05) write often and unpredictably: rare arcane books, histories of what they have witnessed, and many banal ones about trivial subjects. Banal books are real items with near-zero knowledge value. They fill the knowledge need only a little, but collectors and historians value them as records of a Keeper's life.

## Libraries

A building type with shelves, reading seats and an optional scriptorium. Scholars come to a tavern from friendly towns and bring books to give or sell; how many come does not hang on the library's value.

Haulers carry loose books (on the ground, a bench, a stockpile or a library floor) to a bookcase in a Library zone with room, on any level they can reach. A bookcase holds 10, books on their way counted. With no library shelf free, a bookcase elsewhere takes them, then a stockpile, and they move on once a library shelf is free. A shelved book or one lying in a library never goes to a stockpile. A guild book left in a guildhall stays there.

### What a book is worth

Built (#228). One rule, `World::book_worth`, used wherever a book counts.

- **Quality.** A new book gets the roll other made things get, by the writer's skill; a copy or a translation by the scribe's. Books from worldgen, ruins, visitors and a guild's start are rolled at writing skill 5, in worlds begun since; older worlds keep theirs plain.
- **Worth** starts from quality: 10, 15, 22, 32, 50. Then percents are added together: a spell +200, history +50, a map +25, an empty book -50; a named writer +25, a famous one (a ruler, a Keeper, a guild master, a demon's slayer) +100; 1 for each year of age up to 100; +50 when no other living book tells the same.
- In a bookcase it counts in full, elsewhere for half.

It counts once in each of three sums:

- The **library's value**, up to 20,000. Reading there cheers by 1, and by one more from 150, 600, 1,800 and 4,500.
- The **room value**: a twenty-fifth of the books' worth. Room value is no part of the fort's wealth.
- The **fort's wealth**, as "books", or with the vault when a book lies in one.

Good history books by a writer with a name, each the only one, all in bookcases. Reading is the steps of cheer per book read; the last column is the share of a Village (6,000), a Town (14,000), a City (30,000) and a Capital (60,000).

| Books | Worth | Reading | Room value | Of a Village, Town, City, Capital |
|---|---|---|---|---|
| 5 | 165 | 2 | 7 | 3%, 1%, 1%, 0% |
| 20 | 660 | 3 | 28 | 11%, 5%, 2%, 1% |
| 60 | 1,980 | 4 | 85 | 33%, 14%, 7%, 3% |
| 100 | 3,300 | 4 | 142 | 55%, 24%, 11%, 6% |
| 150 | 4,950 | 5 | 213 | 83%, 35%, 17%, 8% |

Beside other goods: one good iron thing is worth 140 and one masterwork of iron 350, one good gold thing 800 and one masterwork of gold 2,000. Those same books are worth 22 each when plain, 33 good, 49 fine, 72 superior and 112 as masterworks.

The library page lists the books with what each adds, the worthiest first.

### Wet books

Built (#229). A paper or parchment book lying in water is soaked, not ruined by chance. A wet book cannot be read, copied or translated; the order waits. Out of the water it dries by itself in 3 days, in half that near heat (16 degrees and up) or in the sun, in twice that in the damp (beside water or out in the rain).

- Under for more than a day in one go: it loses one step of quality, once per soaking, never below plain. A soaking ends when the book is dry.
- Under for 10 days in all: ruined, and lost to flood.
- A slab minds no water. Rot in the open and fire work as before.

Haulers carry a book out of water to the nearest shelf or stockpile with room that is dry. They go only where the water on the way and at the book is no deeper than 4 of 7, and never through magma. With nowhere dry to put it the book stays. A book in somebody's hands is clear of the water and dries.

A wet book is drawn dark, with water on and under it, and its line says "wet" in the water and "drying" out of it.

### The librarian

Built (#230). A post named on the Posts page, for adults only. The fort works without one.

- **Books.** The librarian takes wet books out of water, then loose ones to a library shelf, before any hauler and before their other work, never before a need, an alert or a raider near. They wade no deeper than others (4 of 7) and need no hauling labor. What they cannot take on waits for the haulers.
- **Copies and translations.** One order at a time, at a scriptorium with nothing queued, while no order of the player's waits for a scribe. Any order of the player's sends the librarian's away, even one begun. There must be paper, ink and binding for two such books, and for one more per other scriptorium at work. A copy is made of a book worth 20 or more with no other living book like it and no copy of it here. A translation is made of a book that fewer than half the adults read, into the tongue most of them read, when a scribe reads both. The switch on the library page stops both.
- **Reading.** A book new to the reader also gives some practice: a book of a craft at that craft, any other at writing. It is 5, plus the librarian's writing skill, plus half their wits, in ticks of work, and stops at level 12.
- **Scholars** offer a book of their town's that is not here, if it has one.
- **Asks.** From a City on, a library, as a bookkeeper asks for an office.

| Librarian | Writing, wits | Practice per book | New books from level 5 to 6 | From 10 to 11 |
|---|---|---|---|---|
| Low | 0, 1 | 5 | 24 | 81 |
| Middle | 10, 10 | 20 | 6 | 21 |
| High | 20, 20 | 35 | 4 | 12 |

A reading takes 600 ticks, so the same time at work gives 600. The next reading comes two days later at the soonest.

The library page says who the librarian is and how many books are loose or in water, and which copy or translation is in work.

### Books of their own

Built (#231). Now and then a grown person who may write gets the wish to write a book. Nobody orders it.

- **The wish.** Looked at once a day. One wish is open in the fort at a time, and a person waits a year between two. The chance a year is 1.2% for each point of weight: 1, plus a fifth of their best skill, up to 3 for wits, focus and curiosity, 3 for the old, and up to 3 for what they lived through. That makes about 1 book a year at 20 people and 3 to 4 at 80. Above 80 the chance per person falls, so a great fort writes no more.
- **What they tell.** What weighs most in their life, with some luck. A kind that was written here in the last 6 years counts for less, so the shelf stays mixed. If they have nothing to tell, no wish comes.

| Book | Who can write it | Made as |
|---|---|---|
| Craft | Level 10 or more in a craft; less likely when the fort has such books | Codex |
| Memoir | Anyone with enough to tell; every 15 years at most | Codex |
| Account | Who was here and grown for a raid, a siege, a great beast, a demon, a flood, a great show or the founding | Codex |
| Old home | Who lived 5 years or more in a town and has kin there, living or buried | Codex |
| Verses or hymns | Who has a god, a loss, an old home or a trade to sing of; every 4 years at most | Scroll |
| Letter to the dead | Who lost a partner, child, parent, brother, sister or friend | Scroll |

- **Only what they know.** A moment of the fort is told by those who were here for it. A death is told by kin and friends who lived in the same place then. Nobody writes the same book twice.
- **The text** is kept as facts (who, where, which year), not as words, so it stays right when the people in it are dead. The writer's nature sets the voice: warm, fierce, proud, wary, curious, stern or plain. Copies slip in it as in a history.
- **Writing it.** In their free time, at a free scriptorium, with the fort's paper, ink and binding. The order is: the player, then the librarian, then a wish. An order of the player's sends the writer away, even one who has begun. A wish needs the same spare stock as the librarian's copies. The writer gets up every 200 ticks to eat, sleep or work, and leaves at once for a need, an alert or a raider. A wish with no free bench, stock or hour for 10 days goes away.
- **Readers.** A craft book teaches as any other. A memoir or a letter stirs the reader the first time: see the table.

| Reader of a memoir or letter | Mood, for 4 days |
|---|---|
| A stranger to the writer | +1 |
| Lived in the fort with them | +2 |
| Kin or a friend | +3 |
| The writer | 0 |

The news tells of each finished book, and its Open button opens it. The switch "People write their own books" is on the library page, next to the librarian's, and is on from the start.

## Readable text

Opening a book shows prose rendered from its `contents` through templates, in the author's voice (dry chronicle, boastful saga, fearful rumour). Lost or drifted details appear as they were written, not as the truth.

## Why this is fun

- History becomes a treasure hunt: books point to ruins and artifacts.
- Knowledge is fragile, so protecting the library matters.
- Your own settlement's history gets written by your scholars, then read by people in other civs.
