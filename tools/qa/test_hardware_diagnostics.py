import unittest
from unittest.mock import patch
import hardware_diagnostics as h

class Tests(unittest.TestCase):
    def test_gpu(self):
        self.assertEqual(h.parse_gpu('RTX 3070 Ti, 8192, 555.12')[0]['vram_mib'], 8192)
    def test_missing(self):
        self.assertEqual(h.parse_gpu(None), [])
    def test_invalid(self):
        self.assertEqual(h.parse_gpu('GPU, N/A, 555.12\nGPU, 8192, bad'), [])
    @patch('hardware_diagnostics.platform.system', return_value='Windows')
    @patch('hardware_diagnostics.Path.is_file', return_value=False)
    def test_no_tools(self, *_):
        self.assertEqual(h.collect()['gpu_status'], 'unavailable')
        self.assertIsNone(h.collect()['ram_bytes'])

if __name__ == '__main__':
    unittest.main()
