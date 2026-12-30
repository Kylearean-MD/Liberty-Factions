# Toll collectors

Walt and Dolores answer at Liberty's toll lanes. Neither is a real person, and no actor's voice was copied.

- **Speech:** [Qwen3-TTS-12Hz-1.7B-VoiceDesign](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign) (Apache 2.0), which makes a voice from a description. Each collector is one take of the whole script, cut into lines, because every take is a new voice.
- **Walt:** "A weary, bored middle-aged American man, a toll booth collector at the end of a long night shift. Low, gravelly, flat voice. Speaks slowly and without enthusiasm, sighs, with long pauses between sentences." Seed 1.
- **Dolores:** "A tired, unimpressed middle-aged American woman, a toll booth clerk who has worked this job for thirty years. Slightly raspy, dry, deadpan voice. Speaks slowly, bored, with long pauses between sentences." Seed 1.
- **Radio:** 480 to 2700 Hz, levelled, clipped, with static, crackle and a squelch burst at each end.
- **Files:** WAV files that hold MP3, 22050 Hz, mono, like the game's own.

| File | Line |
|---|---|
| `toll_paid_01` | Toll received. Go on through. |
| `toll_paid_02` | Yeah, got it. Lane's yours. |
| `toll_paid_03` | Paid. Next. |
| `toll_owed_01` | You're short on the toll. Fine. Go ahead. I'm writing it down. |
| `toll_owed_02` | Not enough credits. It goes on your account. |
| `toll_owed_03` | No money, huh? You'll pay it next time. |
| `toll_closed_01` | Nope. This lane's off limits to you. |
| `toll_closed_02` | Not you. Turn it around. |
| `toll_settled_01` | That's your toll debt paid off. Thanks. |
| `toll_settled_02` | Account's clear. Try to keep it that way. |
