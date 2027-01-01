//! The sentences of the books people write of their own wish. A `{slot}` is
//! filled by `ownbook`. Every sentence has to be true of anybody whose facts
//! lead to it: what it adds is a view or a way of talking, never a deed.

use crate::arts::ArtKind;
use crate::ownbook::{OwnForm, Voice};
use crate::people::Home;
use crate::settlement::SettlementKind;
use crate::skills::LABORS;
use crate::{Labors, SPHERES};

pub(crate) type Words = &'static [&'static str];

pub(crate) fn opens(form: OwnForm) -> Words {
    match form {
        OwnForm::Craft => &[
            "This is a book on {trade}, set down at {fort} {in_year} for whoever comes after me.",
            "Everything I know of {trade} is in these pages. It took longer to learn than it will take you to read.",
            "Nobody is born good at {trade}. I was not, and I have not forgotten how that felt.",
            "Most of what is said about {trade} at table is wrong. Here is what stays when the wrong parts are taken out.",
            "I have been asked to write down what I know of {trade}. Nobody asked twice, but once was enough.",
            "Before you touch anything, sit down and read.",
            "You will not learn {trade} from a book. You may learn what to look at while you learn it.",
            "Read this with your hands, not only with your eyes.",
            "Three things make a good hand at {trade}: patience, practice, and somebody who tells you when it is bad. I can be the third.",
            "Ask me how it is done and I talk for too long. So I wrote it down, {in_year}, and now you can stop me when you like.",
            "To the one who takes up {trade} when I am gone: begin here.",
            "A craft that is not written down lives only as long as its oldest hand. That is why there is a book on {trade} now.",
        ],
        OwnForm::Memoir => &[
            "My name is {me}. I am {age} years old as I write this, and I would like to get it down while I still have it right.",
            "I, {me}, begin this {in_year} at {fort}, with no great hopes for my spelling.",
            "Before I forget, or am forgotten: this is how my life went so far.",
            "You who have opened this did not have to. Thank you. I will try to be brief.",
            "At {age} one starts to count. These are the things I count.",
            "Nobody asked me for this book. I am writing it all the same.",
            "Let it be known that {me} was here. The rest of these pages say how.",
            "There is no secret in this book. There is only me, {me}, and how I came to be {age} years old at {fort}.",
            "People ask where I am from, and I give the short answer. This is the long one.",
            "Some lives are sung about. Mine is written down, {in_year}, by the only one who was there for all of it.",
        ],
        OwnForm::Account => &[
            "I was there. I write this down because in a few years it will be told by people who were not.",
            "What follows is what I saw myself. Where I did not see it, I have left it out.",
            "This is set down at {fort} {in_year} by {me}, who was there for it.",
            "They will make a song of it one day, and the song will get it wrong.",
            "If you were there too, you will remember it otherwise. Write your own.",
            "A true account, as far as one pair of eyes can give one.",
            "I have waited until I could write of this with a steady hand.",
            "Children will ask about it, so here it is, in order.",
        ],
        OwnForm::Verses => &[
            "Made at {fort} {in_year}, mostly at night.",
            "To be sung, or hummed, or read by one person alone.",
            "These are by {me}. The good lines came by themselves and the others I had to fetch.",
            "I do not know what they are for. I know I had to make them.",
            "Read them slowly. There are not many.",
            "For anybody who cannot sleep.",
            "I had the tune first. You will have to find your own.",
        ],
        OwnForm::OldHome => &[
            "I live at {fort} now. This book is about the place before it.",
            "Nobody at {fort} asks me about home any more, so I shall tell it to the paper.",
            "I want to write it down before it turns into a story.",
            "Here is a place you have most likely never seen, by one who cannot stop seeing it.",
            "When I close my eyes I am not at {fort}. I am a good way off, and younger.",
            "This is a small book about home, written {in_year} by {me}.",
            "One can leave a place in a morning. To be done with it takes longer, and I am not done.",
        ],
        OwnForm::Letter => &[
            "Dear {dear}, I know that this cannot reach you. I have paper, and I have an evening, and I am writing anyway.",
            "{to}, they tell me letters do not go where you are. I have decided not to ask how they know.",
            "Dear {dear}, I have put this off for as long as I could.",
            "My dear {dear}, I talk to you most days. Tonight I have a pen as well.",
            "To {to}, wherever you are kept. Here is the news from {fort}.",
            "Dear {dear}, it is late and I am still up. You would have something to say about that.",
            "{to}, my {tie}, this is for you, and for nobody else unless they are nosy.",
            "Dear {dear}, I have so much to tell you that I do not know at which end to begin.",
        ],
    }
}

pub(crate) fn closes(form: OwnForm) -> Words {
    match form {
        OwnForm::Craft => &[
            "That is all I can put on paper. The rest is in the doing.",
            "Now close the book and go and do it badly. Then do it again.",
            "If you find a better way, write it on the last page. I left room.",
            "You will forget half of this and learn it again by yourself. Good. That is how it stays.",
            "{me} wrote this. Be kinder to those who learn from you than the work will be.",
            "When you are better at it than I am, come and tell me. I shall pretend to mind.",
            "Everything else I know about {trade} I could only show you.",
            "Here the book stops and your hands begin.",
            "If you have read this far you are serious. Good. Go and start.",
            "Lend this book out. A craft kept in one house dies with the house.",
            "I have left one trick out on purpose. You will know it when you find it.",
        ],
        OwnForm::Memoir => &[
            "That is all of it, or all that I would say to a stranger.",
            "If you knew me, add what I left out. If you did not, this will have to do.",
            "The rest I shall keep. I have not finished with it yet.",
            "Here I put the pen down. There may be more one day. I hope there is.",
            "It was a life like others, and it was mine.",
            "Whoever you are, I hope that yours is going well.",
            "So much for me. Now somebody else should write theirs.",
            "I have read it through, and it is shorter than it felt.",
            "Put it back on the shelf when you are done. I should like to be found again.",
        ],
        OwnForm::Account => &[
            "So it was. I have added nothing.",
            "That is what happened at {fort}. What it was for, you must ask somebody wiser.",
            "I, {me}, say that this is true.",
            "I do not want to see it again, and I am glad that I saw it.",
            "You may trust the order of it. The feelings I have left to you.",
            "Keep this somewhere dry. It should be remembered by more people than saw it.",
            "When they tell it at table, and they will, hold it against this page.",
        ],
        OwnForm::OldHome => &[
            "If you ever pass through, say that {me} sent you.",
            "I do not know if I would like it there now. I know that I liked it.",
            "{fort} is home today. I can write that and mean it, and still write the rest.",
            "That is what I have of it. It weighs nothing, and I have carried it all this way.",
            "Somebody there may be writing about leaving and about me. I hope they are kind.",
            "There. Now it is in two places.",
        ],
        OwnForm::Letter => &[
            "There is more, and there is no more paper. Your {yours}, {me}.",
            "I shall write again when something happens. Your {yours}, {given}.",
            "That is the news. I miss you, which is not news. {given}",
            "Keep me a place. Do not wait up. Your {yours}, {me}.",
            "I shall put this on a shelf, and we can both pretend it is the post. Your {yours}, {given}.",
            "Now I must sleep. Good night, {dear}. Your {yours}, {given}.",
            "You need not answer. Your {yours}, {me}.",
        ],
        OwnForm::Verses => &["That is the last of them."],
    }
}

pub(crate) fn born(here: bool, both: bool) -> Words {
    match (here, both) {
        (false, true) => &[
            "I was born in {place} {in_year}, to {mother} and {father}.",
            "{place} is where I come from. My mother was {mother}, my father {father}, and they had me {in_year}.",
            "My parents were {mother} and {father}. They lived in {place}, and there I was born {in_year}.",
            "It begins in {place} {in_year}, with {mother}, who was my mother, and {father}, who was my father.",
            "{mother} gave birth to me {in_year}, in {place}. {father} was my father.",
            "Of my birth I know only what I was told: {place} was the place, {mother} and {father} were the parents, and it happened {in_year}.",
        ],
        (true, true) => &[
            "I was born right here, {in_year}, to {mother} and {father}.",
            "Unlike most, I never had to find {fort}. I was born in it {in_year}. {mother} and {father} are to thank for that.",
            "My parents, {mother} and {father}, had me here {in_year}, so this fort and I have known each other all my life.",
            "My mother is {mother} and my father is {father}. They had me here at {fort}, {in_year}, and I have yet to see a reason to leave.",
        ],
        (false, false) => &[
            "I was born in {place} {in_year}.",
            "{place} is where I come from. I was born there {in_year}.",
            "My life begins in {place} {in_year}.",
            "Of my birth there is not much to tell. It was in {place}, {in_year}.",
        ],
        (true, false) => &[
            "I was born right here, {in_year}.",
            "My life begins at {fort}, {in_year}. I did not have far to come.",
        ],
    }
}

pub(crate) fn moved(from: Home, to: Home) -> Words {
    match (from, to) {
        (_, Home::Road) => &[
            "{in_year} I took to the road, with no town to call mine.",
            "Then came the road. I set out on it {in_year}.",
            "I left {in_year} with a pack, and I did not ask where the road went.",
            "For a while I lived nowhere. That began {in_year}.",
            "{in_year} I walked out. I had no place in mind, and that suited me.",
            "The road had me next, {in_year}. One sleeps badly on it and sees a lot.",
            "My next home was the road. I took it up {in_year}.",
        ],
        (Home::Town(_), Home::Town(_)) => &[
            "{in_year} I left {from} for {to}.",
            "After {from} came {to}. I moved there {in_year}.",
            "I packed what I had {in_year} and went from {from} to {to}.",
            "The next place was {to}. I had had enough of {from}, or it of me, and I went {in_year}.",
            "From {from} I went to {to}, {in_year}. It was further than it looks on a map.",
        ],
        _ => &[
            "{in_year} I settled in {to}.",
            "I stopped in {to} {in_year}, and stayed a while.",
        ],
    }
}

pub(crate) fn battle(attacked: bool) -> Words {
    if attacked {
        &[
            "{in_year} I marched on {defender} with the host of {attacker}.",
            "I have been in a battle. It was at {defender}, {in_year}, and I came with the ones from {attacker}.",
            "With {attacker} I went against {defender} {in_year}.",
            "There was a war, and {attacker} sent me to {defender} in it, {in_year}.",
        ]
    } else {
        &[
            "{in_year} the host of {attacker} came against {defender}, and I stood with those who met it.",
            "I have been in a battle. It was at {defender}, {in_year}, when {attacker} came.",
            "When {attacker} marched on {defender} {in_year}, I was one of those in the way.",
            "There was a war, and it came to {defender} {in_year}. I fought there against the host of {attacker}.",
        ]
    }
}

pub(crate) fn battle_end(won: bool) -> Words {
    if won {
        &[
            "We won.",
            "The day was ours.",
            "It is called a victory, and it was one.",
            "They broke first.",
        ]
    } else {
        &[
            "We lost.",
            "The day was theirs.",
            "It was a defeat. I have heard it called other things.",
            "We broke first.",
        ]
    }
}

pub(crate) const LED: Words = &[
    "I led the host, so the orders were mine, and so is the rest of it.",
    "The host was under my command that day.",
];

pub(crate) fn came(letter: bool, first: bool, from_town: bool) -> Words {
    match (letter, first, from_town) {
        (true, true, _) => &[
            "You would not know where I live now. We came here {in_year} and began {fort} from nothing.",
            "I helped to begin a new fort {in_year}. It is called {fort}, if you want to look for me.",
        ],
        (true, false, _) => &[
            "I live at {fort} now. I came here {in_year}.",
            "My bed stands at {fort} these days, and has since {in_year}.",
        ],
        (false, true, true) => &[
            "{in_year} I left {from} with a few others, and we began {fort}. There was nothing here but ground.",
            "I was one of those who began {fort}, {in_year}. We had come from {from}, and nobody was waiting for us.",
            "We were the first here. I had walked from {from}, and {in_year} we put down what we carried and called it a fort.",
        ],
        (false, true, false) => &[
            "{in_year} I came here with the first of us. There was nothing here but ground.",
            "I was one of those who began {fort}, {in_year}.",
        ],
        (false, false, true) => &[
            "{in_year} I left {from} and came to {fort}.",
            "The road from {from} ended for me at {fort}, {in_year}.",
            "{in_year} {fort} gave me a bed. Before that I was in {from}.",
            "I heard that {fort} had room. {from} had none for me, or so I felt, and {in_year} I went.",
            "Then {fort}. I came {in_year}, from {from}, with what I could carry.",
        ],
        (false, false, false) => &[
            "{in_year} I came to {fort}.",
            "{fort} let me stay. That was {in_year}.",
            "Then, {in_year}, I came to the gate of {fort} and was let in.",
            "It was {fort} that took me off the road, {in_year}.",
            "I have slept under this roof since {in_year}. I had forgotten what dry was.",
            "{in_year} I knocked at {fort}. Somebody opened, and here I am.",
            "How I came to {fort} is soon told: on foot, and {in_year}.",
        ],
    }
}

pub(crate) const MARRIED: Words = &[
    "I am married to {who}. I have yet to win an argument.",
    "{who} and I are married, and it is the one thing I would do again without thinking.",
    "Of all the people I have met, I kept {who}. We are married.",
    "My {tie} is {who}. There should be a whole book about {him}, and {he} would not allow it.",
    "{who} married me. I have never asked why, in case there is no good answer.",
    "Then there is {who}, my {tie}. If I am better company than I was, that is {his} doing.",
    "To be married to {who} is not always quiet, and I would not want it quiet.",
    "I share my bed and my bad jokes with {who}, my {tie}.",
    "Ask {who} what I am like. {he} is my {tie}, and {he} will tell you more than I do.",
    "There is a second cup on my table, and it belongs to {who}, my {tie}.",
    "I talk in my sleep. {who} told me so, and {he} should know, as my {tie}.",
    "{who} is my {tie}. Everything in this book {he} has heard before.",
];

pub(crate) const MARRIED_SINCE: Words = &[
    "I have a {tie}. It is {who}. I think that the two of you would talk behind my back.",
    "{who} and I are married. I wanted you to hear it from me.",
    "You should know about {who}, who is my {tie}. I told {him} about you.",
];

pub(crate) const CHILD: Words = &[
    "{who}, my {tie}, was born {in_year}.",
    "{in_year} {who} was born, my {tie}, and I slept badly and did not mind.",
    "My {tie} {who} came into the world {in_year}.",
    "I have a {tie}, {who}, born {in_year}. If you meet {him}, say that I wrote this down.",
    "Then {who} was born, {in_year}. I became somebody's parent, which is a trade that nobody teaches.",
    "What I remember of that time is {who}, my {tie}, who was born {in_year}.",
    "One of the good days was {in_year}, when my {tie} {who} was born.",
    "{who} is my {tie}, born {in_year}. I count that among the things I did right.",
    "With {who}, my {tie}, the house got louder. That was {in_year}.",
];

pub(crate) const CHILD_SINCE: Words = &[
    "You have not met {who}, my {tie}. {he} was born {in_year}.",
    "There is a {tie} of mine whom you never saw. {his} name is {who}, and {he} came {in_year}.",
    "{who} was born {in_year}, my {tie}. I tell {him} about you, the better parts.",
];

pub(crate) const CHILDREN: Words = &[
    "I have had {n} children. To name them all here would start a quarrel about the order.",
    "Counting them all, I have had {n} children.",
    "There have been {n} children. I remember every name, whatever they say.",
];

pub(crate) const LOST: Words = &[
    "{who}, my {tie}, died {how} {in_year}.",
    "{in_year} my {tie} {who} died {how}. I have not much more to say about that year.",
    "Then there is {who}, my {tie}, who died {how} {in_year}. I have written this line more than once.",
    "My {tie} {who} is dead. {he} died {how}, {in_year}. People say that it gets lighter.",
    "{who} was my {tie}. {he} was {age} when {he} died {how}, {in_year}.",
    "I lost my {tie} {in_year}. {who} was {age}, and died {how}.",
    "There was {who}, my {tie}. {in_year} {he} died {how}, and it was quiet after that.",
    "It is {who} that I think of most, my {tie}, who died {how} {in_year}.",
    "Then, {in_year}, I had to do without {who}, my {tie}. {he} died {how}.",
    "You will not meet {who}, my {tie}. {he} died {how} {in_year}, and you have missed something.",
    "I still turn round to tell {who} things. {he} was my {tie}, and died {how} {in_year}.",
    "I shall write of {who}, my {tie}, and then go out for air. {he} died {how}, {in_year}.",
    "{age} years is what {who} was given. {he} was my {tie}, and died {how} {in_year}.",
    "Nobody told me what to do with the time after {who} died. {he} was my {tie}, and died {how}, {in_year}.",
];

pub(crate) const LOST_SINCE: Words = &[
    "{who} is gone too. {he} died {how} {in_year}. Perhaps you have met by now.",
    "I must tell you about {who}. {he} died {how}, {in_year}.",
    "You may have company. My {tie} {who} died {how} {in_year}.",
    "{in_year} we lost {who}. {he} died {how}, and I thought of you.",
];

pub(crate) const LOST_UNTOLD: Words = &[
    "{who}, my {tie}, died {in_year}. How it went I was never told.",
    "My {tie} {who} has been dead a good while. It was {in_year}, and more than that I never learned.",
    "{in_year} {who} died, my {tie}.",
];

pub(crate) const LOST_CHILD: Words = &[
    "{who}, my {tie}, was spirited away as a child, {in_year}. Nobody could ever tell me more than that.",
    "{in_year} {who} was taken from us, my {tie}, still a child. They do not come back. I keep an ear open.",
    "I had a {tie}, {who}. {in_year} {he} was spirited away, and I still know what {he} sounded like on the stairs.",
];

pub(crate) const YOU_DIED: Words = &[
    "You died {how}, {in_year}. I write it so that it stands here once, and we can talk of other things.",
    "It is {years} since you died {how}. I do not know if you count where you are.",
    "You were {age} when you died {how}. I still count your years along with mine.",
    "I have gone over it many times: you died {how}, {in_year}, and there was something I had wanted to tell you first.",
    "{in_year} you died {how}. Nobody has sat in your place since, not really.",
];

pub(crate) const YOU_LEFT: Words = &[
    "You have been gone {years}. Nobody could tell me where, so I shall tell you where I am.",
    "You went {in_year}. I have stopped asking and I have not stopped looking up.",
];

pub(crate) const FRIEND_SINCE: Words = &[
    "I am not alone, so do not fret. {who} is a good friend.",
    "{who} sends nothing, because {he} does not know that I am writing. We are friends.",
    "I have {who} to talk to. It is not the same. It is good, and it is not the same.",
    "You will want to know who looks after me. {who} does, as a friend, and I let {him}.",
    "If you can see us: the one beside me is {who}, my friend.",
];

pub(crate) const FRIEND: Words = &[
    "{who} is my friend, and a good one. I have not told {him} that, and now it is in a book.",
    "If I have left something out, {who} will know it. We are friends, and {he} forgets nothing.",
    "A friend is worth a wall. Mine is {who}.",
    "I should name {who} too. Good friends are hard to find, and I found {him}.",
    "With {who} I can sit and say nothing. That is the best sort of friend.",
    "There is always a place beside {who}, my friend, and I have sat in it often.",
    "{who} calls me a friend. I have checked, and {he} means it.",
    "I talk most to {who}. We are friends, and {he} lets me finish.",
    "Everybody needs one person who laughs at the wrong time. I have {who}.",
    "As friends go, {who} is the one I would keep if I had to choose.",
    "Who knows me best? {who}, I should think. We are friends.",
];

pub(crate) fn skill(form: OwnForm, best: bool) -> Words {
    match (form, best) {
        (OwnForm::Craft, true) => &[
            "There is nobody better at {trade} here as I write. I say it because it is so, not to boast.",
            "At the time of writing I am the best hand at {trade} in {fort}. I hope that this book puts an end to that.",
            "Who is the best at {trade} here? At present I am. Somebody must be.",
            "They call me the best at {trade} in {fort}. I would rather be called the first of many.",
            "No hand here is ahead of mine at {trade}. It is lonelier than it sounds.",
            "I looked for somebody at {fort} to learn more {trade} from, and found that they were all looking at me.",
        ],
        (OwnForm::Craft, false) => &[
            "I am a good hand at {trade}, and I know of better. What I lack in gift I have made up in hours.",
            "Others are better at {trade} than I am. They have not written it down.",
            "Better hands than mine are at work here. Ask them as well, if you can get them to stop.",
            "There are some who do it better. I have watched them closely, and the best of this book is stolen.",
            "I was slow to learn {trade}. Slow learners make good teachers, or so I tell myself.",
            "Do not take me for the best there is. Take me for one who has made every mistake once.",
            "When I began, my {trade} made people laugh. It does not any more.",
            "My {trade} has kept me fed, and it has not yet made me famous.",
            "You could find a better master than me. You could also wait a long time for one to sit down and write.",
        ],
        (OwnForm::Letter, _) => &[
            "I do {trade} these days, and people say that I am good at it.",
            "Most of my time goes into {trade}. You may laugh.",
            "They come to me for {trade} now. To me, of all people.",
            "As for me, it is {trade} from morning to night.",
            "My hands are well. They do {trade}, and it keeps them out of trouble.",
            "If you wonder what I do all day, it is {trade}.",
        ],
        (_, true) => &[
            "My work is {trade}. Nobody here does it better, and I have looked.",
            "If I am known for anything, it is {trade}. I am the best that {fort} has.",
            "I am the one they send for when it comes to {trade}.",
        ],
        (_, false) => &[
            "My work is {trade}, and I am good at it.",
            "Most of my days go into {trade}. I have spent them worse.",
            "For a living I do {trade}. It asks for the whole of me, and it gets most.",
            "As for work, it is {trade}. Somebody has to, and I like it better than I say.",
            "I work at {trade}. My hands would tell you so before I did.",
            "{trade} is my trade, and I have no other that is worth the name.",
            "Give me {trade} to do and I am content. I know that it shows.",
            "What I do all day is {trade}. I can think while I do it, and that is where this book comes from.",
            "They know me here for {trade}, as far as they know me for anything.",
            "I am not proud of much, but of my {trade} I am, a little.",
        ],
    }
}

pub(crate) const MASTERWORK: Words = &[
    "{work} of mine was called a masterwork, {in_year}. I have tried to work out what I did otherwise that day, and I think that I only did not hurry.",
    "Once, {in_year}, I made {work} that they called a masterwork. Once is enough to know that it can be done.",
    "I made one masterwork, {work}, {in_year}. I would know it in the dark.",
];

pub(crate) const MASTERWORKS: Words = &[
    "They have called {n} things that I made masterworks. The last was {work}, {in_year}.",
    "{n} masterworks have left my hands, the last of them {work}, {in_year}. I remember the failures better.",
    "I have made {n} masterworks. One never knows beforehand. The last, {in_year}, was {work}.",
];

pub(crate) const FAITH: Words = &[
    "I pray to {god}, keeper of {sphere}, and I believe that I have been heard once or twice.",
    "{god}, who keeps {sphere}, has my prayers. What I get for them is between us.",
    "In all of this I have kept to {god}, keeper of {sphere}.",
    "My god is {god}, and keeps {sphere}. I do not ask for much, and I ask often.",
    "Some will want to know whom I pray to. It is {god}, keeper of {sphere}.",
    "When it matters I turn to {god}, who keeps {sphere}. When it does not, I try to remember to.",
    "I am one of those who hold to {god}. {sphere} is in good hands there.",
    "There is a candle that I light for {god}, keeper of {sphere}. It is a small one.",
    "I talk to {god}, who keeps {sphere}. So far it has been a quiet sort of talk.",
    "Of the gods I know best {god}, keeper of {sphere}. I cannot say if it goes both ways.",
    "My prayers go to {god}, keeper of {sphere}. I keep them short, out of manners.",
    "If this life had a hand in it that was not mine, it was that of {god}, who keeps {sphere}.",
];

/// How a raid came: told at length, in a letter, or in passing.
pub(crate) fn raid(account: bool, letter: bool, siege: bool, one: bool) -> Words {
    match (account, letter, siege, one) {
        (true, _, true, _) => &[
            "{in_year} they came from {from}, {n} of them. They had not come to steal. They had come to stay until we were finished.",
            "{n} of them stood before us {in_year}, and {from} had sent them. It was no raid. It was a siege.",
            "The siege began {in_year}. {from} had sent {n}, and I watched them make camp as if they lived here.",
        ],
        (true, _, false, true) => &[
            "{in_year} a raider came from {from}. Only one, and one is enough when you are not looking.",
            "It was one raider, from {from}, {in_year}. I have heard bigger numbers since, and they are wrong.",
        ],
        (true, _, false, false) => &[
            "{in_year} they came from {from}, {n} of them, with the plain wish to have what was ours.",
            "The call went up {in_year}: raiders from {from}, {n} of them.",
            "There were {n} of them, sent from {from}. That was {in_year}, and it does not feel so long ago.",
            "It was {in_year} that the raiders came. I counted {n}. They were from {from}.",
        ],
        (false, true, ..) => &[
            "They came at us from {from} {in_year}. I wished that you were here, and then I was glad that you were not.",
            "We had raiders {in_year}, from {from}. I am writing to you, so you can see how that ended.",
            "You missed the raiders from {from}. They came {in_year}, and you may count yourself lucky.",
            "{from} sent people to rob us, {in_year}. You would have been furious.",
            "There was trouble with {from} {in_year}. Do not worry. It is over.",
            "It has not been quiet. {in_year} {from} sent its raiders.",
            "There is bad news too. It is {from}: they raided us {in_year}.",
        ],
        (false, false, true, _) => &[
            "I was at {fort} for the siege {in_year}, when {n} came from {from} and did not want to leave.",
            "{in_year} {from} laid siege to us, {n} strong. I have not liked the sound of drums since.",
            "I remember the siege {in_year}. {from} sent {n} against us.",
            "Ask me about sieges, and I shall tell you of the one {in_year}. It was {from}, with {n}.",
            "{in_year} our gate stayed shut. {from} had {n} at our door, and it was a small world for a while.",
            "When {from} sent {n} to sit before our gate, {in_year}, I was inside with the others.",
            "There was a siege {in_year}. {from} had sent {n}, and the days got long.",
        ],
        (false, false, false, _) => &[
            "I was here when the raiders from {from} came, {in_year}.",
            "{in_year} {from} sent raiders against us. I have looked at that road otherwise since.",
            "Raiders came from {from} {in_year}. One does not forget the bell.",
        ],
    }
}

pub(crate) const RAID_NONE_LEFT: Words = &[
    "Not one of them went home.",
    "None of them left. I do not know if {from} ever learned how it went.",
    "They are all still here, under the ground.",
];
pub(crate) const RAID_ONE_LEFT: Words = &[
    "One of them got away. Somebody had to carry the news home.",
    "A single one of them went home.",
];
pub(crate) const RAID_SOME_LEFT: Words = &[
    "In the end {n} of them went home, which is fewer than came.",
    "Only {n} of them walked away.",
    "When it was over, {n} of them were left to go home.",
];
pub(crate) const RAID_ALL_LEFT: Words = &[
    "In the end they went home.",
    "Then, as they had come, they left.",
    "They left on their own feet, all of them.",
];
pub(crate) const RAID_LOOT: Words = &[
    "What they could carry, they took.",
    "Some of what was ours went with them.",
    "We were poorer afterwards, and alive.",
];
pub(crate) const RAID_NO_LOOT: Words = &[
    "Their hands were empty.",
    "Nothing of ours went with them.",
    "We did not lose so much as a spoon.",
];

pub(crate) const FELL: Words = &[
    "{who} did not live to see the end of it.",
    "Among our dead was {who}.",
    "We lost {who} in those days.",
    "Put down the name of {who} with care. {he} died in it.",
    "Ask after {who}, and people look at the floor. {he} is one of our dead.",
];
pub(crate) const FELL_CHILD: Words = &[
    "{who} was a child, and was gone when it was over. Nobody saw how.",
    "When we counted afterwards, a child was missing. That was {who}.",
];
pub(crate) const FELL_CLOSE: Words = &[
    "{who} died in it, my {tie}. I leave a little room here.",
    "My {tie} {who} was one of the dead. I can write the rest because I have to.",
    "Among our dead was {who}, my {tie}.",
];
pub(crate) const NONE_FELL: Words = &[
    "We did not lose a single one of our own. I have counted twice.",
    "Nobody of ours died. I did not expect to be able to write that.",
    "All of ours were at supper afterwards. That is the best line in this book.",
];

pub(crate) fn beast(account: bool, letter: bool) -> Words {
    match (account, letter) {
        (true, _) => &[
            "{in_year} we had {beast} among us.",
            "It was {beast}, and it came {in_year}. I had thought that such things were for songs.",
            "Its name was {it}. {in_year} it was here, at {fort}, as near as the end of a hall.",
            "{it}: I write the name first, because I still find it hard to write. It came {in_year}.",
        ],
        (_, true) => &[
            "{in_year} we had {beast} here. I am not making that up.",
            "You will not believe this, but {in_year} {beast} came to {fort}.",
        ],
        _ => &[
            "{in_year} I saw {beast} with my own eyes.",
            "I was at {fort} when {beast} came, {in_year}.",
            "Then {beast} came, {in_year}. For a while nobody talked of anything else.",
        ],
    }
}

pub(crate) const STRUCK: Words = &[
    "I struck at it. I do not say that it was a good blow, but it was mine.",
    "I was one of those who fought it, and close enough to smell it.",
    "My arm was in that fight. It shook for days.",
    "Somebody had to go at it, and I was among the ones who did.",
];
pub(crate) const WATCHED: Words = &[
    "I did not fight it. I watched, and I do not think that I breathed.",
    "Others fought. I kept out of the way, which is also a skill.",
    "My part in it was to be afraid, and I did that as well as anybody.",
];
pub(crate) const BEAST_DEAD: Words = &[
    "It is dead now. {it} died here, and we saw to it ourselves.",
    "In the end we killed it. It took longer than the songs say.",
    "{it} fell, and for a moment nobody cheered. Then everybody did.",
    "We killed it. I have gone back to look at the spot, and it is only a floor.",
];
pub(crate) const FOUGHT_TOO: Words = &[
    "{who} fought it as well, and should be named.",
    "Do not forget {who}, who stood closer than I would have.",
    "If you want another to ask, {who} was in that fight.",
];

pub(crate) const FLOOD: Words = &[
    "{in_year} the water came in.",
    "We had water in the rooms {in_year}, and nobody had asked for it.",
    "There was a flood {in_year}. One thinks of water as something in a cup.",
];
pub(crate) const FLOOD_MORE: Words = &[
    "Good furniture stood in it, and it did not care what the furniture had cost.",
    "Things that had been dry since they were made stood in it. It makes no noise when it rises. That is the worst of it.",
    "It came to the furniture and did not stop there. I learned that day that a door is not a wall.",
];

/// What a performer did.
pub(crate) fn verb(kind: ArtKind) -> &'static str {
    match kind {
        ArtKind::Dance => "danced",
        ArtKind::Poem => "spoke",
        ArtKind::Music => "played",
    }
}

pub(crate) const SHOW: Words = &[
    "{in_year} {who} {performed} {form} for {n} of us, and I have not heard the tavern so quiet.",
    "{who} {performed} {form} at the tavern {in_year}. There were {n} of us, and nobody reached for a cup.",
    "It was {in_year}, at the tavern. {who} {performed} {form}, and {n} of us forgot what day it was.",
];
pub(crate) const MY_SHOW: Words = &[
    "{in_year} I {performed} {form} at the tavern for {n} of them, and nobody left.",
    "I {performed} {form} {in_year}, for {n} people who had come for the drink. They stayed for me.",
];
pub(crate) const SHOW_MORE: Words = &[
    "You cannot put such a night on paper. I have tried, and this is what came of it.",
    "Later they will say that it was louder, and longer, and that there were more of us. It was as I have said, and it was enough.",
    "A fort is stone and food and beds. For one evening it was something else, and I was there.",
];

pub(crate) const FOUNDED: Words = &[
    "{n} of us came here {in_year}, and where {fort} stands there was only ground.",
    "We were {n} when we began, {in_year}. I could name them all, and I could name what each of them snored like.",
    "{in_year} we stopped walking. There were {n} of us, and this was as good a place as any.",
];
pub(crate) const FOUNDED_MORE: Words = &[
    "The first night belongs to those who were there, and there is not much to see in it: a few people, and the dark, and a list of things to do.",
    "People who came later ask who chose the spot. Nobody did. We put our things down, and then it was chosen.",
    "Every wall you lean on was once a talk between tired people about where a wall should go.",
];

pub(crate) fn place(kind: SettlementKind) -> Words {
    match kind {
        SettlementKind::Town => &[
            "{place} is a town of the {realm}. A trader would tell you about the prices. I would rather tell you about the noise in the morning.",
            "I do not claim that {place} is beautiful. It is a town of the {realm} like many, and it is mine.",
            "On a map {place} is a dot, and the {realm} has many dots. I know this one from the inside.",
            "{place} belongs to the {realm}. It has streets and a smell of its own, and I would know it blindfold.",
            "Ask the {realm} about {place} and they will tell you what it pays. Ask me and we shall be here all night.",
            "Nobody writes songs about {place}. It is a town of the {realm}, and it gets up early.",
            "You would go through {place} in an hour. It is a town of the {realm}, and it took me years to get to the end of it.",
        ],
        SettlementKind::Warren => &[
            "{place} is a warren of the {realm}. It was dug, not built, and it is warmer than you would think.",
            "{place} lies under the ground, a warren of the {realm}. You find your way by the smell of supper.",
            "Strangers hit their heads in {place}. It is a warren of the {realm}, and it was not made for strangers.",
            "I do not claim that {place} is beautiful. It is a warren of the {realm}, and one learns to walk bent there.",
        ],
        SettlementKind::Camp => &[
            "{place} is a camp of the {realm}. Nothing there was meant to last, and some of it has.",
            "{place} is a camp of the {realm}. It is loud, and the smoke gets into everything, and I miss it.",
            "They call {place} a camp of the {realm}, as if it might move tomorrow. It never did in my time.",
            "I do not claim that {place} is beautiful. It is a camp of the {realm}, and one learns to sleep light there.",
        ],
    }
}

pub(crate) const STAYED: Words = &[
    "I was there for {years}, and left {in_year}.",
    "All in all I had {years} in {place}. That ended {in_year}.",
    "I lived there for {years}, until {in_year}. One does not know which day is the last until later.",
    "{years} is a long time to know one place. Mine in {place} came to an end {in_year}.",
    "Count it up and it comes to {years}. I went away {in_year}.",
    "My time there was {years}, and it was over {in_year}.",
    "When I left, {in_year}, I had {years} of {place} behind me.",
];

pub(crate) const LEFT_BEHIND: Words = &[
    "{who} lives there still, my {tie}, as far as I know.",
    "My {tie} {who} stayed. I do not blame {him}, and I hope that {he} does not blame me.",
    "I left my {tie} there. {his} name is {who}, and if you go to {place} you should greet {him}.",
    "At the other end of that road there is {who}, my {tie}.",
    "If {place} still has a light in the window for me, it is {who} who lit it. That is my {tie}.",
    "I think of {who}, my {tie}, going about {his} day in {place} without me.",
    "Somebody has to keep the old door from sticking. In {place} that is now {who}, my {tie}.",
];

/// What an aside is said about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mood {
    Sad,
    Kin,
    Tip,
    Deed,
}

/// Views of the writer's own, after what they told.
pub(crate) fn aside(voice: Voice, mood: Mood) -> Words {
    match (mood, voice) {
        (Mood::Sad, Voice::Warm) => &[
            "I set a cup out now and then.",
            "Talk about your dead. It keeps them in the room.",
            "I do not want it to be forgotten, so here it stands.",
        ],
        (Mood::Sad, Voice::Fierce) => &[
            "I am still angry about it, and I intend to stay so.",
            "Do not tell me that it was meant to be.",
            "Nobody is to call it a mercy in my hearing.",
        ],
        (Mood::Sad, Voice::Wary) => &[
            "Since then I count heads before I sleep.",
            "I had been afraid of just that, and being afraid did not help.",
            "I do not like it when the door stays shut too long.",
        ],
        (Mood::Sad, Voice::Curious) => &[
            "Where does it all go, what a person knew?",
            "I should have asked more questions while I could.",
            "I would give much for one more talk about nothing.",
        ],
        (Mood::Sad, Voice::Proud) => &[
            "I did not let anybody see what it cost me.",
            "I held my head up. It was the one thing left to hold.",
            "They tell me that I bore it well. They were not there at night.",
        ],
        (Mood::Sad, Voice::Stern) => &[
            "There was work the next day, and I did it.",
            "One goes on. That is not the same as getting over it.",
            "Crying does not mend a roof. I know, for I have tried.",
        ],
        (Mood::Sad, Voice::Plain) => &[
            "I shall leave it at that.",
            "I do not have the words for more.",
            "It was a grey sort of day.",
        ],
        (Mood::Kin, Voice::Warm) => &[
            "On the whole I have been lucky in people.",
            "I would not change a thing about that, and I would change a good deal else.",
            "Good company is most of a good life.",
        ],
        (Mood::Kin, Voice::Fierce) => &[
            "Anybody who speaks ill of them will hear from me.",
            "I would fight a bear for any of mine.",
            "You do not choose them, and I would have chosen them.",
        ],
        (Mood::Kin, Voice::Wary) => &[
            "The more one has, the more one listens at night.",
            "I worry about them. It is a way of counting them.",
            "I check on them more often than they know.",
        ],
        (Mood::Kin, Voice::Curious) => &[
            "One never quite knows another person. I go on trying.",
            "I wonder what they would write about me.",
            "I have asked more questions in that house than I got answers.",
        ],
        (Mood::Kin, Voice::Proud) => &[
            "They do me credit, and I have told them so, once.",
            "No house has better.",
            "I have always said that we are a good family, and here is the proof.",
        ],
        (Mood::Kin, Voice::Stern) => &[
            "I do not say such things aloud. It is written now, and that must do.",
            "One looks after one's own. There is no more to it.",
            "I was never soft with them. They know what I mean by it.",
        ],
        (Mood::Kin, Voice::Plain) => &[
            "That is family.",
            "There is not much to add.",
            "It does not sound like much, written down. It was, though.",
        ],
        (Mood::Tip, Voice::Warm) => &[
            "Whoever taught me that, I am in their debt.",
            "Tell the next one, and tell them kindly.",
            "You will be all right. Everybody is clumsy at first.",
        ],
        (Mood::Tip, Voice::Fierce) => &[
            "Anybody who tells you otherwise has never done it.",
            "I will not argue about this one.",
            "If you disagree, come and say it to my face.",
        ],
        (Mood::Tip, Voice::Wary) => &[
            "I have seen it go wrong, and I was glad to be standing where I stood.",
            "Check it twice, and then check it.",
            "It is the day when you feel sure that you should be careful.",
        ],
        (Mood::Tip, Voice::Curious) => &[
            "I have never found out why that is so. It is so.",
            "Try it the other way once, and you will see.",
            "Somebody should look into the reason. I have only the rule.",
        ],
        (Mood::Tip, Voice::Proud) => &[
            "I found that out by myself.",
            "You may say that you have it from me.",
            "It took me years, and you get it for nothing.",
        ],
        (Mood::Tip, Voice::Stern) => &[
            "Do it every time, and not only when somebody is looking.",
            "There is no short way round this.",
            "Do a thing or leave it. Half is worse than nothing.",
        ],
        (Mood::Tip, Voice::Plain) => &[
            "It is as simple as that.",
            "You will see what I mean.",
            "It sounds like nothing. Do it anyway.",
        ],
        (Mood::Deed, Voice::Warm) => &[
            "It was the people beside me that made it bearable.",
            "I have never liked my neighbours so well as on that day.",
            "You learn then whom you would run back for.",
        ],
        (Mood::Deed, Voice::Fierce) => &[
            "I would do it again tomorrow.",
            "Let them remember it, too.",
            "I do not take a word of it back.",
        ],
        (Mood::Deed, Voice::Wary) => &[
            "I do not mind saying that I was frightened.",
            "I have known ever since where every door is.",
            "I have wondered since how near it was to going otherwise.",
        ],
        (Mood::Deed, Voice::Curious) => &[
            "I kept my eyes open. I wanted to know how such a thing is done.",
            "I still have questions about it, and nobody to put them to.",
            "I have tried to find out how it looked from the other side.",
        ],
        (Mood::Deed, Voice::Proud) => &[
            "I was there, and not everybody can say so.",
            "I do not write it to boast. Very well, partly.",
            "I stood straight, whatever anybody tells you.",
        ],
        (Mood::Deed, Voice::Stern) => &[
            "I do not hold with making more of it than it was.",
            "There was work to do afterwards, as there always is.",
            "One does what there is to do.",
        ],
        (Mood::Deed, Voice::Plain) => &[
            "That is how it was.",
            "It was over sooner than one would think.",
            "There is not much more to it than that.",
        ],
    }
}

pub(crate) fn tips(labor: u8) -> Words {
    match LABORS.get(usize::from(labor)).copied() {
        Some(Labors::MINING) => &[
            "Listen to the stone before you strike it. Stone with water behind it has a dull voice.",
            "Never dig out what holds up your own roof. It sounds plain, and still they do it.",
            "Follow the vein and not the map. The map was drawn by somebody who was not there.",
            "Leave a pillar where you would rather have a hall. Halls fall down and pillars do not.",
            "Take the loose stone out as you go. A tunnel full of rubble has only one way out.",
            "Stop when you break into the dark below, and fetch the others. No good thing was ever met down there alone.",
            "A sharp pick and a slow swing beat a blunt pick and a fast one.",
            "Count your steps going in. In the dark it is the only way to know how far out is.",
            "Smell the air at a new face. If it smells of nothing at all, go back.",
            "Keep the floor level. You will thank yourself with the first full barrow.",
            "A crack that was not there yesterday is a letter addressed to you. Read it.",
            "Do not sing while you dig. You will not hear the small stones, and they come first.",
        ],
        Some(Labors::HAULING) => &[
            "Lift with your legs. Your back has to last as long as you do.",
            "Heavy things go low on the pile, and what you need tomorrow goes in front.",
            "Never walk back with empty hands. There is always something that wants to go the other way.",
            "Learn the short way, then learn the safe way. On most days take the safe one.",
            "Food goes before stone. Stone does not rot.",
            "Say it aloud when you come round a corner with a long load.",
            "Put a thing down once, where it belongs. Twice carried is once wasted.",
            "Two half loads are quicker than one dropped load.",
            "Walk on the left and let the ones with the heavier end go first.",
            "Look into a barrel before you lift it. Somebody always lies about what is inside.",
            "Ask where it goes before you pick it up, not when you are on the stair.",
            "Rest before you are tired. After is too late for the back.",
        ],
        Some(Labors::BUILDING) => &[
            "Look twice at what holds up the floor that you stand on.",
            "Every wall is a promise to whoever sleeps behind it.",
            "Check which side you are on before you close the last gap. I shall say no more about that.",
            "A door costs little. To have none costs a great deal on a bad night.",
            "Take stone for what must stand and wood for what must change.",
            "Put the stair where people walk, not where it is easy to cut.",
            "Measure it, go and eat something, and then measure it again.",
            "Begin at the corners. The middle will follow.",
            "Water always finds the lowest stone, so make sure that you know which one that is.",
            "Leave yourself a way out of what you build. It is the oldest joke of the trade, and it is always on somebody.",
            "Do not build in anger. It shows for a hundred years.",
            "A floor is only as good as the supper that can be carried across it in the dark.",
        ],
        Some(Labors::CRAFTING) => &[
            "Look at the piece from the far side before you call it done.",
            "Choose the stuff first and the shape second. A bad board stays a bad board.",
            "Make the same thing ten times. The first nine are the price of the tenth.",
            "People remember a rough edge. Spend the last hour on the edges.",
            "Keep the bench clean. You cannot see a mistake under yesterday's mistakes.",
            "Stop for the day when you begin to argue with the wood.",
            "Sell the good one and keep the crooked one. It will teach you more.",
            "Cut long. You can take away as often as you like, and you can put back never.",
            "If it must be strong, make it plain.",
            "Hold it the way that its owner will. That tells you more than looking.",
            "Warm your hands before fine work. Cold fingers lie.",
            "Put your mark where it can be found and not where it can be seen.",
        ],
        Some(Labors::WOODCUTTING) => &[
            "Decide where the tree will fall, and then stand somewhere else.",
            "Look up first. It is not always the trunk that kills you.",
            "Clear the way behind you before the first cut. You may want it in a hurry.",
            "Leave the young ones. Somebody will need a haft after you.",
            "Cut in dry weather when you can. Wet bark has no respect for boots.",
            "Let the axe do the work. If you are sweating, it wants sharpening.",
            "A leaning tree has made up its mind. Do not argue with it.",
            "Shout before it falls, even if you think that you are alone.",
            "Carry out the branches too. Somebody is cold somewhere.",
            "Dead wood stands still for years and then does not.",
            "Cut low. A high stump is a waste now and a stumble later.",
        ],
        Some(Labors::HUNTING) => &[
            "Walk into the wind, or go home.",
            "The first shot is the one that counts. The second is only noise.",
            "Know what you hunt. A boar and a deer do not forgive the same mistakes.",
            "Do not follow blood into thick cover before you have counted to a hundred.",
            "Bring home what you kill. Meat left lying calls worse things than crows.",
            "Count your arrows on the way out, and again on the way home.",
            "Sit still for longer than you can bear, and then a little longer.",
            "Birds going quiet means that somebody moved. Make sure that it was not you.",
            "Never stand between a mother and her young. No meat is worth it.",
            "Leave the last of any kind. Next year has to eat as well.",
            "Learn to read the ground. It is the only page in the world that is new every morning.",
        ],
        Some(Labors::FARMING) => &[
            "Sow early and count late.",
            "A field lies still in the frost, and so should you. Mend your tools.",
            "Some crops want the sun and some want the dark. Do not try to talk them out of it.",
            "Keep back seed, always. Many a winter table was emptied by a full plate in spring.",
            "What you carry off the field, you owe the field. Put the rot back into the ground.",
            "Walk the rows every day. The plants do not need it, but you will see the trouble while it is small.",
            "Do not plant one thing only. A sickness likes one thing only.",
            "Water in the evening and talk in the morning.",
            "The best tool on a field is the eye of the one who owns it.",
            "Weeds are only early. You have to be earlier.",
            "A late harvest is a gamble, and the sky has better dice.",
        ],
        Some(Labors::WRITING) => &[
            "Write what happened first, and what you think of it after. Most people want the order turned round. Do not give in.",
            "Thin ink is a lie that takes ten years to show.",
            "Read the line aloud. If you run out of breath, so will they.",
            "When you copy, copy. Your own opinion goes in your own book.",
            "Get the names right. If one of them is wrong, nobody will trust the rest.",
            "Keep the pages away from water and from children.",
            "Leave a wide edge. Others will want to answer you.",
            "A short word is a good word. I have tried the long ones.",
            "Never throw a page away on the day that you wrote it.",
            "If you do not know the year, say that you do not know it.",
            "Cut the pen anew before you blame the paper.",
        ],
        Some(Labors::SMITHING) => &[
            "Watch the colour, and never mind how long it takes.",
            "Ask yourself whether it is hot before you reach for it. It is hot.",
            "Fuel first, then ore, then pride.",
            "Strike where the metal wants to go, and then a little further.",
            "A cracked blade looks well until the day that matters. Ring it on the anvil and listen.",
            "Steel is iron that was treated with patience.",
            "Cool it slowly. What is hurried at the end was not worth heating at the start.",
            "Count your hammers at night. The one that is missing is in the bellows.",
            "Do not talk to a smith at the fire, and do not answer when you are the smith.",
            "Charcoal is half the work, and nobody ever praises it.",
            "Burn yourself once and you will respect it. Burn yourself twice and you are not paying attention.",
            "Listen for the note. Good iron sings, and bad iron coughs.",
        ],
        Some(Labors::MEDICINE) => &[
            "Stop the blood first. All the rest can wait, and the blood will not.",
            "Wash your hands. I do not know why it matters, and it matters.",
            "Set the bone once and set it right. Nobody thanks you for the second time.",
            "Talk while you stitch. It is the talking that they remember.",
            "Clean cloth is worth more than clever words.",
            "Some of them you will lose. Learn their names anyway.",
            "Look at the face first and the wound second. The face knows more.",
            "Keep them warm, and keep their friends out of the way.",
            "A fever is a fight. Help the right side, and do not get between them.",
            "Write down what you gave and how much. You will not remember it at the third bed.",
            "Sleep when you can. A tired hand sews a crooked seam.",
        ],
        _ => &[
            "Feed it, then sit with it, then feed it again. That is most of the craft.",
            "Never run from an animal that you mean to lead.",
            "A beast knows that you are afraid, and it knows before you do.",
            "Speak low, and always use the same words.",
            "Do not put the strong ones in with the new ones.",
            "In every quarrel in the pen, take the side of the mother.",
            "Come at them from the side. Straight ahead is how a wolf comes.",
            "Be there every day at the same hour. They can tell.",
            "Let it come to you. If you have to chase it, you have already lost that day.",
            "Feed the shy ones first, and far from the others.",
            "If it bites you, ask yourself what you did. You did something.",
        ],
    }
}

pub(crate) const HYMNS: &[[&str; 2]] = &[
    [
        "{god}, I have little, and most of it small.",
        "I bring you the morning. I bring you it all.",
    ],
    [
        "{god}, keep the stair and the ones on the stair,",
        "the ones who are careless, the ones who take care.",
    ],
    [
        "I said it to {god} and I said it out loud:",
        "let me be useful and never too proud.",
    ],
    [
        "{god} does not answer. {god} is not deaf.",
        "I say it again with what breath I have left.",
    ],
    [
        "When nobody listens, {god} hears it still,",
        "the hammer, the baby, the wind on the hill.",
    ],
    [
        "For bread and for lamplight, for {god} and for sleep,",
        "for those who are with me and those in the deep.",
    ],
];

/// One for each sphere a god may keep, in the order of `SPHERES`.
pub(crate) const SPHERE_VERSES: [[[&str; 2]; 2]; SPHERES.len()] = [
    [
        [
            "The light goes down the shaft as far as light can go,",
            "and where it cannot go I carry it below.",
        ],
        [
            "Good morning, old fire, come over the wall.",
            "You're late for the most of us. Shine on us all.",
        ],
    ],
    [
        [
            "The moon has a face, and it turns it away.",
            "I ask for one thing, and I ask every day.",
        ],
        [
            "Half of it's shining and half of it's shy.",
            "I know how it feels, and I wave at the sky.",
        ],
    ],
    [
        [
            "The row that was empty is heavy and bent.",
            "I count what was given and not what was spent.",
        ],
        [
            "Bread is a promise that somebody kept.",
            "It came up in silence while everyone slept.",
        ],
    ],
    [
        [
            "Once for the iron and once for the hand,",
            "and once for the thing that they make, that it stand.",
        ],
        [
            "It comes to me cold and it leaves me aglow.",
            "I ask for the heat, and the hand to go slow.",
        ],
    ],
    [
        [
            "I asked for no battle. I asked for the gate,",
            "a friend on each side of me, not to be late.",
        ],
        [
            "The drum says tomorrow, the drum says today.",
            "I hold up my shield, and I hold it, and pray.",
        ],
    ],
    [
        [
            "All water is going to one water's side,",
            "and something in me goes out with the tide.",
        ],
        [
            "I put down my ear to a shell on the shelf.",
            "It told me a story. It told it itself.",
        ],
    ],
    [
        [
            "The door has no handle, the door has no key.",
            "They went through it quietly. Leave it for me.",
        ],
        [
            "You come for the king and you come for the cook.",
            "I'd like one more page, if you'd lend me the book.",
        ],
    ],
    [
        [
            "A pot and a fire and a light on the wall:",
            "whoever is hungry, there's room for us all.",
        ],
        [
            "Somebody's sweeping and somebody sings.",
            "I ask to be kept in the middle of things.",
        ],
    ],
    [
        [
            "The track in the mud has the rain in its heel.",
            "Run well, little brother. I pay for my meal.",
        ],
        [
            "The leaves did not move, and the leaves had an ear.",
            "Go quietly, all of you. Somebody's near.",
        ],
    ],
    [
        [
            "It walks on the hill and it speaks in the stone,",
            "and nobody under it feels quite alone.",
        ],
        [
            "The thunder is clearing its throat in the night.",
            "I count until seven, and then it's all right.",
        ],
    ],
    [
        [
            "Under the cellar, the dark and the damp;",
            "under the dark there is one with a lamp.",
        ],
        [
            "Deep is a word with no floor to it, friend.",
            "I let down a line, and I can't find the end.",
        ],
    ],
    [
        [
            "One for the taking and two for the toss,",
            "and three for the grace to be good at a loss.",
        ],
        [
            "The dice have no eyes, but they find me the same.",
            "I blow on them nicely. I call them by name.",
        ],
    ],
];

pub(crate) const FORT_VERSES: &[[&str; 2]] = &[
    [
        "At {fort} there's a door, and the door has a light,",
        "and somebody sits with it most of the night.",
    ],
    [
        "They cut it from nothing, a stone at a time.",
        "Now children run up it, and old people climb.",
    ],
    [
        "Sing for {fort}, for the floor and the beam,",
        "the stew on the fire, the breath and the steam.",
    ],
    [
        "The hammers have stopped and the corridors cool.",
        "The last one to bed is a saint or a fool.",
    ],
    [
        "There's somebody snoring three walls down from me.",
        "I wouldn't be anywhere else I could be.",
    ],
    [
        "The bread's in the oven, the bolt's on the gate.",
        "Come in, if you're coming. It's only just eight.",
    ],
];

pub(crate) const HOME_VERSES: &[[&str; 2]] = &[
    [
        "In {place} the evening came down like a hand.",
        "I never said thank you. I do understand.",
    ],
    [
        "I dream about {place}, and there in the dream",
        "nobody has left, and the kettles all steam.",
    ],
    [
        "{place} is a long way from here and from me.",
        "I shut both my eyes, and I have it for free.",
    ],
    [
        "There's a lane out in {place} I could find with no light,",
        "and I go there and back again most of the night.",
    ],
    [
        "The mornings in {place} were noisy and long.",
        "I hear them at night, and I hum them along.",
    ],
    [
        "If somebody's going to {place}, let me know.",
        "I'd send a hello there, and ask about snow.",
    ],
    [
        "My feet still know {place}, and they still know the way.",
        "I tell them tomorrow. I tell them each day.",
    ],
];

pub(crate) const LOST_VERSES: &[[&str; 2]] = &[
    [
        "There is bread on the table and {who} is not there.",
        "I cut it for two and I talk to the chair.",
    ],
    [
        "I have told the name {who} to the wall and the well.",
        "They keep it. They're good at it. Stones never tell.",
    ],
    [
        "Say {who} for the first cup, say {who} for the last,",
        "and then fill it up again. Evenings go fast.",
    ],
    [
        "What {who} used to hum I have hummed to the end.",
        "I don't have the voice for it. Neither, my friend.",
    ],
    [
        "I saw a back turning, I saw a grey sleeve.",
        "It wasn't {who}. But I liked to believe.",
    ],
    [
        "The snow does not know it, the kettle does not,",
        "that {who} is away. And I nearly forgot.",
    ],
    [
        "I kept you a question, {who}, for the spring.",
        "It's nothing important. It's only a thing.",
    ],
];

pub(crate) const LAST_VERSES: &[[&str; 2]] = &[
    [
        "That is the song, and it's short, and it's done.",
        "Whoever comes after can make a new one.",
    ],
    [
        "Now put out the candle and leave me the rest.",
        "The ones with no ending are often the best.",
    ],
    [
        "I have no more lines, and it's late, and it's cold.",
        "Sing it or burn it. It does as it's told.",
    ],
    [
        "Turn over the page, and the page will be white.",
        "I leave it for you. Have a very good night.",
    ],
    [
        "If you didn't like it, then tell it to me.",
        "I'd rather have that than a nod and some tea.",
    ],
    [
        "Enough now, enough, and a yawn, and a stretch.",
        "The rest of the words are for others to fetch.",
    ],
];

pub(crate) fn craft_verse(labor: u8) -> &'static [[&'static str; 2]] {
    match LABORS.get(usize::from(labor)).copied() {
        Some(Labors::MINING) => &[
            [
                "Pick on the stone, and the stone on its own:",
                "everyone answers at last to the stone.",
            ],
            [
                "Down with the morning and up with the moon,",
                "and whistling the half of a very old tune.",
            ],
        ],
        Some(Labors::HAULING) => &[
            [
                "One for the barrel and two for the stair,",
                "and nobody asks you how it got there.",
            ],
            [
                "Whatever you own, it was carried by me,",
                "and nobody wrote it down. Now you can see.",
            ],
        ],
        Some(Labors::BUILDING) => &[
            [
                "Lay it on level and lay it on true,",
                "and it will be standing when I am quite through.",
            ],
            [
                "A wall is a question, a door is a yes.",
                "I leave you the window. You only need guess.",
            ],
        ],
        Some(Labors::CRAFTING) => &[
            [
                "The thing in my hand was a thing in my head.",
                "My hand never did it the way my head said.",
            ],
            [
                "A cut and a cut and a cut and a stop.",
                "The floor has the best of it, out in the shop.",
            ],
        ],
        Some(Labors::WOODCUTTING) => &[
            [
                "It took all those years to get up to the sky,",
                "and I am the one who must tell it goodbye.",
            ],
            [
                "The rings in the middle were there before me.",
                "I counted them, sitting. I said sorry, tree.",
            ],
        ],
        Some(Labors::HUNTING) => &[
            [
                "Softly, then softly, then softer than that.",
                "The wind has my name, and it hangs on my hat.",
            ],
            [
                "It looked at me once, and it knew, and it ran.",
                "I wished it good luck, as a good hunter can.",
            ],
        ],
        Some(Labors::FARMING) => &[
            [
                "Put it in darkness and leave it alone.",
                "More has come up so than ever was sown.",
            ],
            [
                "The worm and the weather, the crow and the clay:",
                "I work for all four of them, day after day.",
            ],
        ],
        Some(Labors::WRITING) => &[
            [
                "The ink has gone dry and the candle is low.",
                "I wrote it all down, and I still do not know.",
            ],
            [
                "A word is a small thing. It fits on a nail.",
                "You hang up your coat there, and out comes a tale.",
            ],
        ],
        Some(Labors::SMITHING) => &[
            [
                "Breathe in the bellows and breathe out the spark.",
                "The hammer says morning to all of the dark.",
            ],
            [
                "It's red and it's yellow, it's white and it sings.",
                "You have to be quick if you want to make things.",
            ],
        ],
        Some(Labors::MEDICINE) => &[
            [
                "Hold still, little brother, hold on to my sleeve.",
                "I sew and I sew, and you are not to leave.",
            ],
            [
                "The cloth and the kettle, the needle, the light.",
                "I sit by the bed, and we both win the night.",
            ],
        ],
        _ => &[
            [
                "It came when I called it and ate from my palm.",
                "One of us two is the reason we're calm.",
            ],
            [
                "It sniffed at my hand, and it thought, and it stayed.",
                "That is the best bargain that ever was made.",
            ],
        ],
    }
}
