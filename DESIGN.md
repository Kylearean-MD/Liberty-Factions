# Liberty-Factions design

Goal: make joining a faction rewarding, make minor factions worth aligning with, and let players shape their alliances around how they like to play.

## Ground rules

- Single player first.
- New code goes in its own files, with small hooks into the existing code, so that upstream Liberty updates still merge.
- Everything is off unless `Factions.enabled` is `true`.
- Story and mission ships do not affect faction systems.
- Territory is fixed at first. Shifting borders come later.
- Finish one faction, the Junkers, completely before extending steps 2 to 5 to all 55.

## Faction profiles

One data file gives each faction:

- Resources: what it controls.
- Methods: how it controls them (mining, trade, combat, piracy, smuggling, manufacturing, salvage).
- Territory: where it operates, following from resources and methods.
- Culture: flavor, the least important of the four.

Tolls, permits and perks are read from the profile. Example: the Junkers hold scrap metal, through salvage and smuggling.

The profiles are in `Rust/liberty-game/src/content/faction_profiles.ini`: 46 factions, with needs and territory taken from the game's own markets and bases. Only the Junkers are gone over. The rest are drafts. Each also names a headquarters. Story-only factions have none.

## Standings

Limits: Hostile to -0.6, Unwelcome to -0.2, Neutral to +0.6, Partner from there. A Member is a Partner who has joined, which needs a way to join (step 4). The reputation screen shows the standing, and a faction's page shows its profile. The table is the plan: of it, only tolls and refused lanes work so far.

| Standing | Trade lanes | Permits | Other |
|---|---|---|---|
| Hostile | Refused | None | Shot on sight, no docking |
| Unwelcome | Double toll | None | Frequent scans |
| Neutral | Normal toll | For sale | |
| Partner | Free | Free | Escorts for hire |
| Member | Free | Free | Signature gear; free escorts with a high combat rating |

- Killing a faction's ships, trespassing, or doing its primary work without a permit costs standing.
- Killing a faction's enemy raises standing with it, by less than the standing lost with the victim.
- Trespassers are warned before they are punished.
- There is always a way back: bribes and amnesty jobs.
- Alliances cost something: membership closes rivals' doors.

## Tolls and territory

- Every trade lane has an owner in the game's data. In Liberty it is always the police.
- The normal toll is 3 credits a kilometer of lane, so 90 to 315 in Liberty. A toll covers its lane for 10 minutes, both ways, so nobody pays twice when pirates stop the ride.
- A player who cannot pay rides on credit. Each such ride costs 0.01 reputation with the owner. The debt is paid in full in space, as soon as the player has the money. It is kept in the save, and shown on the faction's page.
- A Hostile player is refused, and has to fly.
- The lane's owner hails the player from the ring when a toll is paid, put on credit or refused, and by comm when a debt is paid off. In Liberty, two toll collectors with their own recordings, Walt and Dolores, take turns. Elsewhere it is a pilot, with lines that the game recorded for cargo scans. The chat always says what happened. The voice comes the first time for each kind of event after loading, and about one time in three after that.
- A base's space reaches 10 km. The nearest base decides whose space it is.
- An Unwelcome player there is warned, and has 2 minutes to dock or leave. After that, each minute costs 0.05 reputation and adds 1 heat. A Hostile player is only told.
- Nothing is charged or counted while a mission is running, or inside a trade lane.
- The base hails the player over the comm, with a pilot's voice and face from its faction and lines the game already has: to keep out, when the trespass counts, or a threat when Hostile. A hail lost to another transmission, such as the clearance to launch, is repeated until it is heard. Tolls and warnings are also written in the chat.

## Gear scans

- Each faction's own guns (`fc_j_gun01_mark02` is the Junkers') have a lowest standing in the game's shops. A player below it has no permission to carry the gun, mounted or not. A gun that no shop sells is for Partners. The houses' guns are sold everywhere and are never an offense.
- Only a scan finds it. The scans are the game's own: patrols that already look for contraband. Those who are Unwelcome are scanned twice as often. Every patrol now says so when it scans the player, also pirates, who used to do it without a word, and the chat shows it. A pilot who is drawn into a fight, or does not get close enough within 30 seconds, breaks off and may try again later. Nobody scans the player in the first 30 seconds after launch.
- The gun's card says whose it is, the standing it needs and the player's own: at the dealer, in the inventory, and for loot in space.
- Only the faction whose gun it is objects. It fines the player a quarter of the guns' price, at least 100 credits, and takes 0.03 standing. Who cannot pay owes it, like a toll. The guns stay.
- After a fine, that faction leaves the player's guns alone for 10 minutes. A scan in that time ends with the usual "you're clean" line, and the chat says how long is left. When a scan finds cargo that they want as well, the pilot demands the cargo, and the chat tells about both.

## Permits

- A permit gives a Neutral player a Partner's freedom to carry the faction's guns. Pirates scan for ordinary cargo that they want, and theirs also pays them off: they leave the cargo alone. The others still look for contraband.
- The faction's people sell it in bars, anywhere, among their other offers. It costs 3000 credits at a standing of 0, less for those they like and more for those they do not. Partners need none, and nobody sells to those who are Unwelcome.
- It lasts 120 minutes in space and is kept in the save. The player is told 10 minutes before the end, and can buy the next one from then on.
- People in bars do not speak to those below a standing of 0, except to sell a permit, and then they offer nothing else.
- The chat tells the time left at each launch, and the debug panel shows it all the time. The faction's page shows the time left or the price. The card of a gun says when a permit covers it.
- Only factions with guns of their own sell permits. Companies and houses have nothing to permit yet.
- Next: doing what a faction lives by in its space, such as salvage in the Junkers' debris fields, without a permit.

## Voices (Liberty's toll collectors written, the rest planned)

New lines for new events: tolls, trespass, Wanted and Hunted, aces arriving, hired escorts, takeovers.

- The game can already play them. Its voices are lists of named lines, a line can be added to an existing voice, and each can have its own WAV or MP3 file. What is missing is choosing and sending a line when something happens.
- New characters speak the new lines: a toll dispatcher for each house, the Junkers' lookout, bounty hunter aces. The original pilots keep their own voices, and no actor's voice is copied without permission.
- Speech comes from a text-to-speech program that runs on the player's or developer's computer, or from people. A radio filter helps it fit in.
- Record in batches, from a script kept with the code. Every line also shows as text, so a missing file is not a problem.
- First batch: Liberty's toll collectors, two voices with ten lines each. The recordings are part of the program. `Rust/liberty-client/src/common/faction_voices/README.md` says how they were made.
- Next: collectors for the other houses, in their own accents, and the trespass lines.

## Combat rating

A measure of skill, separate from the character's level.

- Same scale as NPC ship levels (1 to 25), up to 40.
- Raised only by kills. A kill at the player's own rating is worth 0.1. The value halves for every 2 levels below and doubles for every 2 above, up to 0.3.
- Replaces net worth when NPC pilots size the player up. An ambient ship flees when hostile ships, the player included, are over 70% of the strength around it. In the original game patrols and defenders never do. Mission and story ships keep the original rule.
- Level still follows net worth, and still opens equipment and missions.
- Every character starts at 1. This is for new characters; older saves are not converted.
- Fame cuts both ways: later, a high rating draws bounty hunters and backup.

## Heat

How hard a faction in one system looks for the player. The game itself spawns ships at a fixed level for each zone, whatever the player does.

- Each ambient ship the player destroys adds 1, up to 20. Mission and story ships do not count.
- Heat starts to cool 3 minutes after the last kill, then loses 1 every 2 minutes.
- Heat is not saved: loading a game clears it.

| Level | From | Who answers |
|---|---|---|
| Calm | 0 | The usual ships |
| Noticed | 4 | The faction's ships from 2 to 4 levels above the zone's, twice as often |
| Wanted | 10 | From 6 to 9 levels above, three times as often, and always hostile. Half the time an allied faction in the system answers instead, if it has stronger ships. Companies never do |
| Hunted | 16 | As Wanted, but three wings at once, and more of them in one fight. One wing is aces: a leader 6 levels above the player's combat rating and wingmen 3 above, up to 19. They come from the faction, its friends in the system, or bounty hunters if the faction is on terms with them |
| War (later) | | Capital ships with escorts |

A faction can only send ships it has. The Liberty Police stop at level 4, so the Navy matters. The Junkers have no allies.

## Finite fleets (planned, nothing written)

Ships should not appear out of nowhere. Every ship a faction flies is one it built, crewed and still owns, and a destroyed ship is a loss. In theory a player can wipe out a faction's fleet. For the Liberty Navy that means thousands of ships, with small craft replaced quickly.

### A ship's life

1. **Built** at a shipyard, from the faction's resources. The game already has shipyards: Norfolk and Baltimore in New York, Southampton in New London, Yokohama in New Tokyo, Yukawa in Honshu, Oder in New Berlin, Alster in Hamburg, and Tripoli in Omicron Gamma. Factions without one buy ships, capture them, or build slowly at a home base. The Junkers would rebuild wrecks from scrap.
2. **Delivered** to a base, along real routes, so the delivery can be attacked.
3. **Crewed** by a pilot from that base. Pilots are a second limit: a faction can have hulls and nobody to fly them, or only green pilots.
4. **Assigned** to a patrol, escort, trade run or reserve.
5. **Returns** to a base for repair and rearming.
6. **Lost** when destroyed, for good. A pilot may eject and fly again.

### How it can run

Flying thousands of ships at once is not practical, and the original game only creates ships near the player.

- Keep a register: one small record per ship, with its owner, type, level, home base, task, rough position, damage and pilot.
- Away from the player, advance the register in coarse steps, including fights between factions.
- Near the player, turn the records of ships that would really be there into flying ships. Turn them back into records, with their damage, when the player leaves.
- Ships enter view from a base, a gate, a lane or a patrol route. If no ship is free, none comes.
- Heat then draws on real reserves. A hunt pulls ships from other patrols, which leaves gaps elsewhere, and backup takes as long as the trip does.
- Save the register with the character.

### Starting numbers

To be tuned in play:

| | Fleet | Replacement |
|---|---|---|
| Major navy | Thousands of fighters, dozens of capital ships | Fighters fast, capital ships very slowly |
| Police, large pirate groups | Hundreds | Moderate |
| Minor factions | Dozens to a few hundred | Slow |

Replacement depends on shipyards, resources and money. Losing a shipyard, its supply convoys or its mining slows it.

### What it gives the player

- Lasting damage: a gutted faction patrols less, answers heat with less, and loses influence.
- Reasons to raid or guard shipyards, convoys and pilots, which suits combat, trade and piracy alike.
- Work for allies: deliver materials, escort new ships, replace losses.
- Named aces who survive, remember the player and come back.

### Bringing a faction down (proposal)

One pilot should be able to hurt a faction, but not finish it alone.

Fleet size is not enough protection. In two test sessions the player destroyed 166 ships in about 45 minutes and 118 in about 32, roughly 220 an hour, mostly at levels 1 and 2. At that rate 3,000 ships with no replacements last about 14 hours. So:

- **Replacements outpace one pilot.** While its shipyards and supplies hold, a major faction replaces small craft faster than one player can destroy them. Killing patrols alone never wins. The way in is through shipyards, convoys and money.
- **It falls in stages**, and each stage has to be held:

| Stage | What it takes | What changes |
|---|---|---|
| Strong | | Normal |
| Strained | Heavy losses, or supplies cut | Fewer patrols, green pilots, calls on friends |
| Broken | Shipyards stopped and the fleet mostly gone | Pulls back to its HQ, loses outer systems |
| Fallen | HQ defenses beaten in a siege | Its systems are up for grabs |

- **It fights back.** A strained faction hires bounty hunters, borrows ships from friends, and gathers what is left at its HQ, so the last part is the hardest.
- **The siege needs an ally.** HQ defenses and capital ships are beyond one ship. The player needs Member standing with a rival, and that rival needs enough ships of its own to commit.
- **It recovers when left alone.** Stages slip back over days of game time.
- **Limits.** Only one faction can be under siege at a time. The four house navies can lose systems but not fall, at least at first, because the story and most docking depend on them.

### Economic takeover (proposal)

A faction can also be bought, starved or made dependent without a shot. It is slower and quieter than a siege, and the prize arrives intact: ships, bases and pilots change owner instead of being destroyed.

| Stage | What it takes | What changes |
|---|---|---|
| Independent | | Normal |
| Dependent | A rival supplies most of a good it cannot do without | The rival gets better prices and lower tolls |
| Indebted | It cannot pay for ships, fuel or pilots, and borrows | Fewer replacements, bases put up as security |
| Controlled | The rival owns its debt and most of its bases' trade | Bases and systems change owner, or it carries on as a subsidiary |

**Ways to do it:** undercut its trade, buy up what it needs, take its customers, lend to it, buy its bases one at a time, or pay its pilots to leave.

**How it fights back:** tariffs and bans on the rival's goods, loans from friends, new suppliers, smuggling, seizing the rival's property, and in the end force. Pushed too far, an economic takeover can start a war.

**Who it works on:**

- Companies: fully. They can be bought outright.
- Navies and police: they cannot be bought, but a house short of money builds fewer ships and gives up outer systems.
- Pirates: by cutting off their buyers, paying for protection, or hiring them.

**What the player can do:** haul goods for either side, break or enforce an embargo, smuggle, lend money, carry offers and bribes, or raid convoys to help a buyer. This gives traders and smugglers the same weight as fighters.

**Not alone either.** Prices are fixed in the original game, so one player could haul the best route forever. Here:

- Prices move with supply, and a flooded market stops paying.
- Only a faction can take over another. The player backs one, and needs Member standing to have a say.
- Factions trade far more in total than one ship can carry. The player tips a close contest.

**Combined.** The two routes feed each other. Raids on convoys push a faction into debt, and a faction in debt cannot replace its losses. The quickest takeover uses both.

**Afterwards.** The scene moves from the HQ's bar to the same room with a contract on the table: the buyer, the old leaders, and any rival with a better offer. A deal keeps more of the old faction's people, shops and standings than a siege does.

### Who takes over (proposal)

Each faction gets one base as its HQ. When it falls, a truce holds there for a while, and representatives of the claimants wait in the HQ's bar.

- **Claimants** are the two to four factions with the best claim: influence in the system, ships to hold it, and part in the siege.
- **The player decides** if they did enough of the work. Otherwise the strongest claimant takes it, and the player hears about it in the news.
- **Each system is settled separately**, so an empire can be split.
- **Every offer has a price.** Each representative says what they would do with the system and what they offer. The chosen one rewards the player, and the others remember it.

| Choice | Result |
|---|---|
| Give it to a claimant | Their tolls, laws, shops and patrols. Best reward, worst for their rivals |
| Restore the old faction under new leaders | Weak, and in the player's debt: high standing, but it needs protection |
| Make it neutral ground | No tolls or permits, little protection, more pirates |
| Walk away | Claimants fight over it, and the strongest wins |

- **The new owner has to hold it.** It must send real ships from its register, which thins it elsewhere, and rivals attack during the handover. The player can help or change sides.
- **A fallen faction is not erased.** Survivors turn up as a few hidden raiders, and can return if the new owner weakens.

Still open:

- Which base is each faction's HQ, and what about factions with no base?
- How much work earns the decision?
- What happens to a base's shops, missions and people when its owner changes?
- Should the player ever be able to claim a system themselves?

### Expansion in the background (proposal)

Factions gain and lose ground without the player, much as the background simulation in Elite Dangerous moves influence between factions. Two differences: the map only moves while this character is being played, and influence is backed by ships from the register, not just a percentage.

The influence tracker is the start of this. It already gives each faction a share of every system visited, and moves it when ships are destroyed.

**The tick.** At a set interval of game time, every system updates its shares from:

- ships each faction keeps there, and losses since the last tick
- trade delivered, mining and missions done, by anyone, the player included
- money: income, debts, and who supplies what it needs
- bases it owns, and friends or enemies present

**What a faction does with it:**

| Situation | Action |
|---|---|
| Strong at home, with ships to spare | Expands into a neighboring system, preferring one with resources it needs |
| Two hostile factions with nearly equal shares | Conflict: both commit ships, and the loser gives up ground or a base |
| A neighbor in debt or short of a key good, with money to spare | Economic takeover: supplies it, lends to it, then buys it out |
| Two friendly factions with nearly equal shares | Share it, with split tolls |
| Losing at home | Recalls ships and gives up outlying systems |

Character comes from the faction profile. A trading company expands along trade routes and buys its way in. Pirates move into badly patrolled systems. Navies answer threats near home.

**Keeping it stable.** Left alone, one faction must not eat the map:

- Distance and size cost more: every extra system thins the fleet.
- A home system is much harder to take than an outlying one.
- Neighbors join forces against a faction that grows too fast.
- Few borders move at once, and slowly. The player should notice change, not chaos.
- House capitals and story systems stay fixed at first.

**How the player sees it:** a faction layer on the navigation map with arrows for growth and decline, news and bar rumors about conflicts, and different patrols, tolls and prices on arrival. Conflicts offer missions for both sides, so the player can tip a close one.

**How to test it.** Run the simulation by itself, without the game, for thousands of game hours and many random starts. Check how often a faction dies, how fast borders move, and whether it settles. This should come before any of it reaches play.

### Risks to settle first

- A faction must be able to fall without breaking the story, missions or docking. Bases stay standing and change owner.
- Factions fighting each other must not empty the map, or hand it all to one of them, without the player. The simulation outside the game has to show this first.
- Space must not feel empty at the start, so the numbers have to support today's traffic.
- Mission and story ships stay outside the register at first.

### Steps

1. Count only: give each faction a fleet size, subtract losses, add replacements, and show it in the debug panel. Spawning does not change.
2. Limit spawning and heat to the ships that are left. Liberty first.
3. Give each ship its own record, home base and pilot, and save them.
4. Make ships come from real bases and routes, with travel time.
5. Tie building to shipyards, resources and convoys.
6. Background expansion: first as a simulation outside the game, then in the debug panel, then moving real borders.
7. Moving prices: supply and demand at bases, and an income for each faction. Useful on its own, and needed for economic takeovers.
8. Stages, sieges, buyouts, HQs and takeovers. Try the whole chain on one small faction first.

Step 1 is small and shows whether the numbers work. Steps 3 to 8 are the largest piece of work in this plan.

## Signature equipment

One or two items per faction that add a capability, not just bigger numbers. Examples: a scan-shielded cargo hold for the Junkers, better ore yield for a mining faction.

Carrying faction gear without permission is an offense, discovered only by a scan.

## Build order

1. Combat rating and fleeing (combat rating works in play)
2. Faction profiles, and standings on the reputation screen (written, not yet tested in play)
3. Tolls and territory warnings, by who owns the lane or base (work in play)
4. Permits and gear scans (gear scans work in play, permits written, not yet tested in play)
5. Signature equipment
6. Backup and escorts, and the first voices. Heat levels up to Wanted work in play. Hunted is written, not yet tested in play
7. Finite fleets. Counting fleets (its step 1) can start any time after faction profiles

The influence tracker records each faction's share of a system and moves it when ships are destroyed. It only writes to the log for now.

## Settings

In `Liberty.ini`, section `[Factions]`:

| Key | Default | Effect |
|---|---|---|
| `enabled` | `false` | Turns the faction systems on |
| `combat_rating` | `true` | Set to `false` to keep net worth as the player's strength |
| `panel` | `false` | Starts with the debug panel open. Ctrl+F12 opens and closes it |
| `heat` | `true` | Set to `false` to keep the usual ships whatever the player does |
| `heat_quiet` | `180` | Seconds after the last kill before heat cools |
| `heat_cooldown` | `120` | Seconds for one kill to cool off |
| `flee_above` | `0.7` | Part of the strength around it that must be hostile before an ambient ship flees from the player |
| `tolls` | `true` | Set to `false` for free trade lanes |
| `toll_voices` | `true` | Set to `false` for the pilots' lines instead of the toll collectors |
| `toll_voice_chance` | `0.33` | How often a toll is spoken after the first time, from 0 to 1. The chat always shows it |
| `toll_rate` | `3` | Credits for each kilometer of lane |
| `gear_scans` | `true` | Set to `false` to let patrols ignore the guns |
| `gear_fine` | `0.25` | Part of the guns' price that is the fine |
| `scan_chance` | not set | How likely each patrol is to scan the player, from 0 to 1, in place of the game's chances. `1` is good for testing |
| `permits` | `true` | Set to `false` for no permits |
| `permit_price` | `3000` | Credits at a standing of 0 |
| `permit_minutes` | `120` | How long a permit lasts in space |
| `territory` | `true` | Set to `false` for no trespass warnings |
| `territory_km` | `10` | How far a base's space reaches |
| `trespass_grace` | `120` | Seconds to dock or leave after the warning |
| `kill_share` | `0.001` | Influence moved by one kill |
