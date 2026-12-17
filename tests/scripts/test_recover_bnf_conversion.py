from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
import unittest

script = Path(__file__).resolve().parents[2] / "scripts/recover_bnf_conversion.py"
spec = spec_from_file_location("recover_bnf_conversion", script)
conversion = module_from_spec(spec)
spec.loader.exec_module(conversion)

ANCHOR = "<gap>::=<unit>|<gap><unit>"
DAMAGED = r"<unit>::=' '|'\t'|\r'"
PUBLISHER = r"<unit>::=' '|'\t'|'\r'"


class BnfConversionTest(unittest.TestCase):
    def test_exact_publisher_mapping_with_unicode_and_crlf(self):
        markdown = f"Résumé\r\n```bnf\r\n{ANCHOR}\r\n  {DAMAGED}\r\n```\r\n"
        recovered, edits = conversion.recover(markdown, ["Cover", f"{ANCHOR}\n{PUBLISHER}"])
        self.assertEqual(recovered, markdown.replace(DAMAGED, PUBLISHER))
        self.assertEqual(len(edits), 1)
        edit = edits[0]
        self.assertEqual((edit["pdf_page"], edit["pdf_extracted_line"]), (2, 2))
        self.assertEqual(edit["markdown_line"], 4)
        offset = edit["original_byte_offset"]
        original = markdown.encode()
        self.assertEqual(recovered.encode(), original[:offset] + b"'" + original[offset:])

    def test_unanchored_ambiguous_or_different_sources_cannot_modify_input(self):
        markdown = f"```\n{ANCHOR}\n{DAMAGED}\n```\n"
        exact_page = f"{ANCHOR}\n{PUBLISHER}"
        for pages in [
            [PUBLISHER],
            [exact_page, exact_page],
            [exact_page.replace(r"\r", r"\n")],
        ]:
            with self.subTest(pages=pages):
                self.assertEqual(conversion.recover(markdown, pages), (markdown, []))
        self.assertEqual(conversion.recover(markdown * 2, [exact_page]), (markdown * 2, []))
        self.assertEqual(conversion.recover(DAMAGED, [exact_page]), (DAMAGED, []))


if __name__ == "__main__":
    unittest.main()
