#!/usr/bin/python3
"""python3 tests/test_cosmic_config.py"""
import importlib.util, os, subprocess, sys, tempfile, unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "lib/cosmic_config.py"
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("cosmic_config", SCRIPT)
cc = importlib.util.module_from_spec(spec); spec.loader.exec_module(cc)

APP = "com.eddownes.StudioDisplayApplet"
ONE_LINE = 'Some((["a.Left"],["com.system76.CosmicAppletInputSources","b.Right", "c.Right"]))'
MULTI = 'Some(([\n    "a.Left",\n], [\n    "com.system76.CosmicAppletInputSources",\n    "b.Right",\n]))'


class Keys(unittest.TestCase):
    def test_new_file(self):
        self.assertEqual(cc.keys_set("", "/x/studio-brightness-key"),
            '{\n    BrightnessDown: "/x/studio-brightness-key down",\n    BrightnessUp: "/x/studio-brightness-key up",\n}\n')

    def test_keeps_other_entries_and_is_repeatable(self):
        old = '{\n    Terminal: "foo \\"x\\"",\n    BrightnessUp: "old",\n    KeyboardBrightnessUp: "kbd",\n}\n'
        once = cc.keys_set(old, "/x/studio-brightness-key")
        self.assertEqual(once, cc.keys_set(once, "/x/studio-brightness-key"))
        self.assertIn('Terminal: "foo \\"x\\"",', once)
        self.assertIn('KeyboardBrightnessUp: "kbd"', once)
        self.assertNotIn('"old"', once)
        self.assertEqual(once.count("BrightnessUp"), 2)
        self.assertTrue(once.endswith(",\n}\n"))

    def test_one_line_file(self):
        new = cc.keys_set('{Terminal: "t", BrightnessUp: "old"}', "/x/studio-brightness-key")
        self.assertIn('Terminal: "t"', new)
        self.assertEqual(new.count("{"), 1)
        self.assertTrue(new.rstrip().endswith("}"))

    def test_remove_only_ours(self):
        mine = cc.keys_set('{\n    Terminal: "t",\n}\n', "/x/studio-brightness-key")
        self.assertEqual(cc.keys_remove(mine).split(), '{ Terminal: "t", }'.split())
        other = '{\n    BrightnessUp: "someone-elses",\n}\n'
        self.assertEqual(cc.keys_remove(other), other)


class Panel(unittest.TestCase):
    def test_add_remove_round_trip(self):
        for text in (ONE_LINE, MULTI, MULTI.replace("com.system76.CosmicAppletInputSources", "z.Other")):
            added = cc.panel_add(text, APP)
            self.assertEqual(added.count(APP), 1)
            self.assertGreater(added.index(APP), added.index("],") if "]," in added else added.index("]"))
            self.assertEqual(cc.panel_add(added, APP), added)
            self.assertEqual("".join(cc.panel_remove(added, APP).split()), "".join(text.split()))

    def test_unknown_format_is_refused(self):
        with self.assertRaises(ValueError):
            cc.panel_add("None", APP)


class EndToEnd(unittest.TestCase):
    def test_fresh_account(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d); system = d / "system" / cc.PANEL; system.parent.mkdir(parents=True)
            system.write_text(ONE_LINE)
            env = dict(os.environ, XDG_CONFIG_HOME=str(d / "cfg"), COSMIC_SYSTEM_CONFIG=str(d / "system"))
            run = lambda *a: subprocess.run([sys.executable, "-I", SCRIPT, *a], env=env).returncode
            self.assertEqual(run("panel-check", APP), 1)
            self.assertEqual(run("panel-add", APP), 0)
            self.assertEqual(run("panel-check", APP), 0)
            self.assertEqual(run("keys-check"), 1)
            self.assertEqual(run("keys-set", "/x/studio-brightness-key"), 0)
            self.assertEqual(run("keys-check"), 0)
            self.assertEqual(run("keys-remove"), 0)
            self.assertFalse((d / "cfg/cosmic" / cc.KEYS).exists())
            self.assertEqual(system.read_text(), ONE_LINE)


unittest.main()
