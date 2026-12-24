#!/usr/bin/env python3
"""Fails on purpose, for the experiment this branch is."""
import unittest


class Broken(unittest.TestCase):
    def test_it(self):
        self.fail("on purpose")


if __name__ == "__main__":
    unittest.main()
