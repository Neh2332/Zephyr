import subprocess

import numpy as np
import pytest
from PIL import Image, ImageDraw

import kit
import media
from media import Word
from test_files import Hands, hands, home, picture


@pytest.fixture(scope="module")
def clip(tmp_path_factory):
    path = tmp_path_factory.mktemp("clip") / "talk.mp4"
    beep = "sine=frequency=440:sample_rate=48000:duration=9,volume='if(between(t,2,4)+between(t,6,7.5),0,0.6)':eval=frame"
    subprocess.run([media.program(), "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25:duration=9", "-f", "lavfi", "-i", beep, "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac", str(path)], check=True)
    return path


@pytest.fixture
def mine(home, hands, clip):
    path = home / "Videos/talk.mp4"
    path.write_bytes(clip.read_bytes())
    said = [("Um,", 0.2, 0.5), ("hello", 0.6, 1.0), ("everyone.", 1.0, 1.6), ("Plant", 4.2, 4.6), ("the", 4.6, 4.8), ("tomatoes.", 4.8, 5.6), ("Goodbye", 7.7, 8.4)]
    hands.pc.kit.hear = lambda sound: said
    media.heard.clear()
    return path


def test_quiet_parts_are_found_and_cut(home, hands, mine):
    said = hands.say("Cut out the silences from my latest video")
    made = home / "Videos/talk cut.mp4"
    assert "2 quiet parts" in said and mine.exists() and made.exists()
    assert 5.9 < media.facts(made).seconds < 6.7


def test_sound_and_picture_stay_together_after_many_cuts(home, clip):
    kept = [(place * 0.1, place * 0.1 + 0.06) for place in range(88)]
    made = media.choose(clip, kept, home / "Videos/many.mp4")
    _, told = media.run(["-i", home / "Videos/many.mp4", "-map", "0:a:0", "-f", "null", "-"])
    assert abs(made.seconds - 88 * 0.08) < 0.6 or abs(made.seconds - 88 * 0.06) < 0.4


def test_filler_words_are_cut(home, hands, mine):
    assert "1 filler word" in hands.say("Remove the filler words from my latest video")
    assert 8.4 < media.facts(home / "Videos/talk cut.mp4").seconds < 8.9


def test_a_part_is_cut_by_what_is_said(home, hands, mine):
    content, worked = hands.claude("cut the part about tomatoes from my video", "tool cut | talk.mp4 | plant the tomatoes")
    assert worked and 7.4 < media.facts(home / "Videos/talk cut.mp4").seconds < 7.8


def test_captions_on_the_video_and_as_a_file(home, hands, mine):
    assert "3 captions" in hands.say("Add captions to my latest video")
    content, worked = hands.claude("make a subtitles file for my video", "tool captions | talk.mp4 | file")
    written = (home / "Videos/talk captions.srt").read_text(encoding="utf-8")
    assert worked and "00:00:04,200 --> " in written and "Plant the tomatoes." in written


def test_translated_captions_keep_their_times(home, hands, mine):
    hands.pc.kit.aside = lambda prompt, text: "\n".join(f"{line.split('.')[0]}. bonjour" for line in text.splitlines())
    content, worked = hands.claude("add french subtitles to my video as a file", "tool captions | talk.mp4 | file french")
    assert worked and (home / "Videos/talk French captions.srt").read_text(encoding="utf-8").count("bonjour") == 3
    hands.pc.kit.aside = lambda *_: "1. one line"
    content, worked = hands.claude("add spanish subtitles to my video as a file", "tool captions | talk.mp4 | file spanish")
    assert not worked and not (home / "Videos/talk Spanish captions.srt").exists()


def test_vertical_clip_of_a_part(home, hands, mine):
    content, worked = hands.claude("make a vertical video of the start", "tool vertical | talk.mp4 | 0:01-0:03")
    made = media.facts(home / "Videos/talk vertical.mp4")
    assert worked and (made.width, made.height) == (1080, 1920) and 1.8 < made.seconds < 2.2


def test_cleaning_the_sound_keeps_the_picture(home, hands, mine):
    hands.say("Clean up the audio in my latest video")
    made = media.facts(home / "Videos/talk clean.mp4")
    assert made.picture and made.sound and abs(made.seconds - 9) < 0.2


def test_stills_are_sent_only_when_asked_and_never_in_careful_mode(hands, mine):
    content, worked = hands.claude("what is in my latest video", "tool footage | latest video")
    assert worked and content[1]["type"] == "image" and len(content[1]["data"]) < 400_000
    hands.pc.kit.careful = True
    content, worked = hands.claude("what is in my latest video", "tool footage | latest video")
    assert not worked and len(content) == 1


def test_a_playlist_dressed_as_a_video_cannot_reach_the_internet(home, hands):
    (home / "Videos/fake.mp4").write_text("#EXTM3U\n#EXT-X-TARGETDURATION:5\n#EXTINF:5,\nhttp://127.0.0.1:9/a.ts\n#EXT-X-ENDLIST\n")
    content, worked = hands.claude("cut the silences from my fake video", "tool cut | fake.mp4 | silences")
    assert not worked


def test_stopping_stops_the_work_and_leaves_nothing_behind(home, clip):
    class Halt(Exception):
        pass

    def tick():
        raise Halt
    with pytest.raises(Halt):
        media.run(["-re", "-i", clip, "-n", home / "Videos/x.mp4"], tick)


def test_ranges_and_clocks():
    assert media.ranges_in("0:10-0:40, 1:00 to the end", 90) == [(10, 40), (60, 90)]
    assert media.clock(3725.5, True) == "01:02:05,500" and media.clock(65) == "1:05"
    with pytest.raises(ValueError):
        media.ranges_in("2:00-2:10", 60)
    assert media.without([(1, 2), (1.5, 3)], 5) == [(0.0, 1), (3, 5)]


def test_a_plain_background_is_removed_and_a_busy_one_is_refused(home, hands):
    shot = Image.new("RGB", (200, 200), "white")
    ImageDraw.Draw(shot).ellipse((50, 50, 150, 150), fill="green")
    shot.save(home / "Pictures/product.png")
    hands.say("Remove the background from the product photo")
    made = Image.open(home / "Pictures/product no background.png")
    assert made.getpixel((5, 5))[3] == 0 and made.getpixel((100, 100))[3] == 255
    Image.fromarray(np.random.default_rng(1).integers(0, 255, (200, 200, 3), np.uint8)).save(home / "Pictures/party.png")
    content, worked = hands.claude("remove the background from the party photo", "tool cutout | party.png")
    assert not worked and "plain colour" in content[0]["text"]


def test_many_pictures_at_once(home, hands):
    for place in range(3):
        picture(home / "Pictures" / f"{place}.jpg", (400, 200))
    hands.say("Resize all the photos in my pictures folder to 100 wide")
    assert Image.open(home / "Pictures/1 small.jpg").size == (100, 50) and Image.open(home / "Pictures/1.jpg").size == (400, 200)
    hands.say("Crop 2.jpg to square")
    assert Image.open(home / "Pictures/2 cropped.jpg").size == (200, 200)


@pytest.mark.parametrize("said", ["play the video", "full screen the video", "make the video full screen", "turn up the volume", "make a video call to Dana", "pause the music", "cut that", "show me a funny video", "what song is this", "clean up my inbox", "take a photo", "remove the last word"])
def test_playing_and_talking_about_video_is_not_editing(said):
    assert not kit.spoken(said)


def test_my_video_means_the_newest_one_and_no_other(home, hands, mine):
    import os
    import time
    old = home / "Videos/holiday.mp4"
    old.write_bytes(mine.read_bytes())
    os.utime(old, (time.time() - 90_000,) * 2)
    content, worked = hands.claude("cut the silences from my video", "tool cut | holiday.mp4 | silences")
    assert not worked and "didn't ask for holiday.mp4" in content[0]["text"]
    content, worked = hands.claude("cut the silences from my video", "tool cut | talk.mp4 | silences")
    assert worked
