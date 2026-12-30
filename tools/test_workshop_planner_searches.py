"""Release builds identify library searches without packaging Rust symbols."""
from contextlib import redirect_stderr
from io import StringIO
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_planner as release  # noqa: E402
from test_workshop_planner import LUA, blob, section  # noqa: E402


class SearchBuild(unittest.TestCase):
    def test_build_keeps_names_for_translation(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(release.shutil, "which", return_value=True), \
                patch.object(release.worker, "build", side_effect=OSError("stop before Cargo")) as build:
            with self.assertRaisesRegex(OSError, "stop before Cargo"):
                release.compile_and_test(1, Path(tmp))
            build.assert_called_once_with(Path(tmp) / "orders.wasm", 1, symbols=True)

    @unittest.skipUnless(shutil.which("node"), "needs Node to validate the module")
    def test_only_selected_searches_reach_the_receipt(self):
        # The fourth function has memcmp's signature. Text in the heap and
        # names of unrelated functions must not affect the list of bindings.
        fake = b"F[8]=D.X.memchr"
        marker = b"build_only_name"
        binary = (b"\0asm\1\0\0\0"
                  + section(1, bytes.fromhex("03 60 01 7f 01 7f 60 00 01 7f 60 03 7f 7f 7f 01 7f"))
                  + section(3, b"\x04\0\0\1\2")
                  + section(5, b"\x01\0\1")
                  + section(7, b"\x04\x05input\0\0\x06decide\0\1\x0aoutput_len\0\2\x06memory\2\0")
                  + section(10, b"\x04" + blob(b"\0A\0\x0b") * 4)
                  + section(11, b"\x01\0A\0\x0b" + blob(fake)))
        def named(name):
            names = b"\x02\0" + blob(marker) + b"\x03" + blob(name)
            return binary + section(0, blob(b"name") + section(1, names))

        self.assertEqual(release.search_helpers(release.planner.render(binary)), [])
        # bcmp only promises zero or nonzero. Keep the original function.
        self.assertEqual(release.search_helpers(release.planner.render(named(b"bcmp"))), [])
        pages = release.planner.render(named(b"memcmp"))
        self.assertEqual(release.search_helpers(pages), ["memcmp"])
        self.assertFalse(any(marker.decode() in page for page in pages.values()))

        # One that takes other arguments than the Lua form knows, or a clone of
        # it, still runs, and the build says so.
        for name in (b"roundf", b"memcmp.12", b"_RNvNtC_17civvis_foundation7specmap10same_bytes"):
            with redirect_stderr(StringIO()) as said:
                self.assertEqual(release.search_helpers(release.planner.render(named(name))), [])
            self.assertIn("::warning title=A planner routine lost its Lua form", said.getvalue())
        for name in (b"memcmp", b"bcmp", b"memcmp_12"):
            with redirect_stderr(StringIO()) as said:
                release.planner.render(named(name))
            self.assertEqual(said.getvalue(), "")

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_the_search_for_an_escape_stops_at_every_byte_that_ends_text(self):
        subprocess.run([LUA, "-e", """
            M,X = {},{}
            dofile("Memory.lua")
            dofile("Natives.lua")
            local work = 0
            M.step = function(_,n) work=work+n end
            local m = setmetatable({}, {__index=function() error("past memory") end})
            -- The slice ends where the memory does. Its header lies in front.
            local size = 12*4
            local function text(filler)
                for i=0,size-1 do M.store8(m,64+i,filler(i)) end
            end
            for i=0,15+size/4 do m[i]=0 end
            local function ask(base,length,index,control)
                m[0],m[1],m[2] = base,length,index
                X.skip_to_escape(m,0,control)
                assert(m[0]==base and m[1]==length)
                return m[2]
            end
            local function ends(c,strict) return c==34 or c==92 or strict and c<32 end
            for c=0,255 do
                for _,at in ipairs{0,1,2,3,4,5,6,7,21,46,47} do
                    text(function(i) return i==at and c or 97+i%7 end)
                    for start=0,at,at>8 and 5 or 1 do
                        for base=64,67 do
                            local index = start+64-base
                            if index>=0 then
                                local length = 64+size-base
                                -- Without the argument controls are forbidden.
                                for control=0,2 do
                                    local strict = control>0
                                    local want = ends(c,strict) and at+64-base or length
                                    local argument = nil
                                    if control<2 then argument=control end
                                    assert(ask(base,length,index,argument)==want)
                                end
                                -- A shorter slice ends in front of the byte.
                                assert(ask(base,at+64-base,index)==at+64-base)
                            end
                        end
                    end
                end
            end
            -- A long text lets the interface run in between.
            for i=16,16+4095 do m[i]=0x61626364 end
            m[16+4096]=0x61622264
            work = 0
            assert(ask(64,4*4096+4,0)==4*4096+1 and work==2048)
        """], cwd=release.planner.HERE, check=True)

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_memcmp_uses_only_the_first_differing_byte_within_the_slice(self):
        subprocess.run([LUA, "-e", """
            M,X = {},{}
            dofile("Memory.lua")
            dofile("Natives.lua")
            local m = setmetatable({}, {__index=function() error("past memory") end})
            for i=0,31 do m[i]=0 end
            assert(X.memcmp(m,128,128,0)==0)
            for a=0,3 do
                for b=64,67 do
                    -- A later byte points in the opposite direction. For
                    -- a short tail it may still be in the same word.
                    for i=0,31 do
                        M.store8(m,a+i,255)
                        M.store8(m,b+i,1)
                        M.store8(m,b+i+1,255)
                        assert(X.memcmp(m,a,b,i)==0)
                        assert(X.memcmp(m,a,b,i+1)==254)
                        assert(X.memcmp(m,a,b,33)==254)
                        assert(X.memcmp(m,b,a,33)==4294967296-254)
                        M.store8(m,a+i,0)
                        M.store8(m,b+i,0)
                        M.store8(m,b+i+1,0)
                    end
                end
                for n=1,32 do assert(X.memcmp(m,a,128-n,n)==0) end
            end
        """], cwd=release.planner.HERE, check=True)

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_aligned_memcmp_stops_on_the_first_different_word(self):
        subprocess.run([LUA, "-e", """
            M,X = {},{}
            dofile("Natives.lua")
            -- Two long equal prefixes end in one word with two differences.
            -- Neither an out-of-range byte nor the next word may decide a tail.
            local function check(words,tail,expected)
                local seen = {}
                local m = setmetatable({}, {__index=function(_,i)
                    assert(i%1==0 and not seen[i])
                    seen[i] = true
                    local offset = i%1024
                    assert(offset<=words, "read past the unequal word")
                    if offset<words then return 4294967295 end
                    return i<1024 and 0x01ff3040 or 0xff013040
                end})
                assert(X.memcmp(m,0,4096,words*4+tail)==expected)
                assert((seen[words] or false)==(tail>0))
                assert((seen[1024+words] or false)==(tail>0))
            end
            for _,words in ipairs{0,1,63,256} do
                for tail=0,2 do check(words,tail,0) end
                for _,tail in ipairs{3,4,5,1200} do check(words,tail,254) end
            end
        """], cwd=release.planner.HERE, check=True)

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_memcmp_preserves_every_signed_byte_difference_after_an_equal_prefix(self):
        subprocess.run([LUA, "-e", """
            M,X = {},{}
            dofile("Memory.lua")
            dofile("Natives.lua")
            -- The last word ends at the memory boundary. Equal low bytes
            -- are nonzero and later bytes differ in the opposite direction.
            local m = setmetatable({}, {__index=function() error("past memory") end})
            for i=0,7 do m[i]=4294967295 end
            for offset=0,3 do
                for i=0,3 do
                    local a,b = offset,24
                    for j=0,7 do
                        M.store8(m,a+j,255-j)
                        M.store8(m,b+j,255-j)
                    end
                    if i<3 then M.store8(m,a+5+i,0) end
                    for d=1,255 do
                        M.store8(m,a+4+i,255)
                        M.store8(m,b+4+i,255-d)
                        assert(X.memcmp(m,a,b,4+i)==0)
                        assert(X.memcmp(m,a,b,8)==d)
                        assert(X.memcmp(m,b,a,8)==4294967296-d)
                    end
                end
            end
        """], cwd=release.planner.HERE, check=True)
