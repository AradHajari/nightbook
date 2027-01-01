# All tables

Made by `run.py report write` from [results/](results/). What they mean is in [README.md](README.md).

### Main: funes-memory

For the same tokens: one default call, its answer cut after the last whole hit that fits. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Up to 500 | Up to 1000 | Up to 2000 | Up to 4000 |
|---|---|---|---|---|
| Vixi Memory | 18% | 60% | 61% | 61% |
| Funes | 11% (+7: +1 to +14) ▲ | 31% (+29: +21 to +36) ▲ | 60% (+1: -5 to +8) | 71% (-11: -17 to -4) ▼ |
| Funes, text only | 16% (+2: -5 to +9) | 40% (+20: +12 to +28) ▲ | 63% (-3: -8 to +3) | 74% (-13: -19 to -7) ▼ |
| MemPalace | 3% (+15: +10 to +21) ▲ | 18% (+42: +36 to +48) ▲ | 27% (+34: +27 to +41) ▲ | 34% (+27: +20 to +34) ▲ |
| agentmemory | 9% (+9: +3 to +15) ▲ | 15% (+45: +38 to +51) ▲ | 23% (+38: +31 to +46) ▲ | 26% (+35: +28 to +42) ▲ |
| agentmemory, smart search | 9% (+9: +2 to +16) ▲ | 12% (+48: +41 to +55) ▲ | 12% (+49: +41 to +56) ▲ | 12% (+49: +41 to +56) ▲ |
| ai-memory | 0% (+18: +13 to +23) ▲ | 0% (+60: +54 to +66) ▲ | 0% (+61: +55 to +67) ▲ | 0% (+61: +55 to +67) ▲ |
| Longhand | 1% (+17: +11 to +23) ▲ | 5% (+55: +48 to +62) ▲ | 6% (+54: +48 to +61) ▲ | 9% (+52: +45 to +59) ▲ |
| Longhand, search | 7% (+11: +5 to +17) ▲ | 17% (+43: +36 to +49) ▲ | 26% (+34: +27 to +42) ▲ | 31% (+29: +22 to +37) ▲ |
| ripgrep, most words first | 4% (+14: +8 to +20) ▲ | 8% (+52: +46 to +59) ▲ | 11% (+49: +43 to +56) ▲ | 17% (+43: +36 to +51) ▲ |
| ripgrep, newest first | 0% (+18: +13 to +23) ▲ | 0% (+60: +53 to +66) ▲ | 0% (+60: +54 to +67) ▲ | 1% (+60: +54 to +66) ▲ |

One default call, cut at the exact token, also in the middle of a hit. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Whole answer | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|---|
| Vixi Memory | 61% | 37% | 61% | 61% | 61% |
| Funes | 80% (-19: -25 to -14) ▼ | 43% (-6: -14 to +2) | 54% (+7: +0 to +14) ▲ | 64% (-3: -10 to +3) | 74% (-13: -19 to -7) ▼ |
| Funes, text only | 81% (-20: -26 to -15) ▼ | 51% (-14: -22 to -6) ▼ | 56% (+5: -2 to +11) | 69% (-8: -14 to -2) ▼ | 76% (-15: -21 to -9) ▼ |
| MemPalace | 34% (+27: +20 to +34) ▲ | 17% (+19: +12 to +26) ▲ | 22% (+39: +32 to +46) ▲ | 31% (+30: +23 to +37) ▲ | 34% (+27: +20 to +34) ▲ |
| agentmemory | 26% (+35: +28 to +42) ▲ | 12% (+25: +18 to +31) ▲ | 19% (+42: +35 to +49) ▲ | 23% (+37: +30 to +45) ▲ | 26% (+35: +28 to +42) ▲ |
| agentmemory, smart search | 12% (+49: +41 to +56) ▲ | 9% (+27: +21 to +34) ▲ | 12% (+49: +42 to +56) ▲ | 12% (+49: +41 to +56) ▲ | 12% (+49: +41 to +56) ▲ |
| ai-memory | 0% (+61: +55 to +67) ▲ | 0% (+37: +31 to +43) ▲ | 0% (+61: +55 to +67) ▲ | 0% (+61: +55 to +67) ▲ | 0% (+61: +55 to +67) ▲ |
| Longhand | 24% (+37: +29 to +44) ▲ | 5% (+32: +25 to +39) ▲ | 6% (+55: +49 to +62) ▲ | 8% (+53: +46 to +60) ▲ | 14% (+47: +40 to +54) ▲ |
| Longhand, search | 31% (+29: +22 to +37) ▲ | 16% (+21: +14 to +28) ▲ | 22% (+39: +32 to +47) ▲ | 28% (+33: +26 to +41) ▲ | 31% (+29: +22 to +37) ▲ |
| ripgrep, most words first | 17% (+43: +36 to +51) ▲ | 5% (+32: +26 to +38) ▲ | 10% (+51: +45 to +58) ▲ | 12% (+49: +42 to +55) ▲ | 17% (+43: +36 to +51) ▲ |
| ripgrep, newest first | 1% (+60: +54 to +66) ▲ | 0% (+37: +31 to +43) ▲ | 0% (+60: +54 to +67) ▲ | 0% (+60: +54 to +67) ▲ | 1% (+60: +54 to +66) ▲ |

Search, then open hits in their order until 4,000 tokens are read:

| Tool | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|
| Vixi Memory | 37% | 61% | 62% | 67% |
| Funes | 43% (-6: -14 to +2) | 54% (+7: +0 to +14) ▲ | 64% (-3: -9 to +4) | 74% (-7: -13 to -1) ▼ |
| Funes, text only | 51% (-14: -22 to -6) ▼ | 56% (+5: -2 to +11) | 69% (-7: -13 to -1) ▼ | 76% (-9: -15 to -3) ▼ |
| MemPalace | 17% (+19: +12 to +26) ▲ | 22% (+39: +32 to +46) ▲ | 31% (+31: +24 to +38) ▲ | 34% (+33: +26 to +40) ▲ |
| agentmemory | 12% (+25: +18 to +31) ▲ | 19% (+42: +35 to +49) ▲ | 23% (+38: +31 to +46) ▲ | 26% (+41: +33 to +48) ▲ |
| agentmemory, smart search | 9% (+27: +21 to +34) ▲ | 12% (+49: +42 to +56) ▲ | 12% (+49: +42 to +57) ▲ | 32% (+34: +27 to +42) ▲ |
| ai-memory | 0% (+37: +31 to +43) ▲ | 0% (+61: +55 to +67) ▲ | 0% (+62: +55 to +68) ▲ | 10% (+57: +50 to +64) ▲ |
| Longhand | 5% (+32: +25 to +39) ▲ | 6% (+55: +49 to +62) ▲ | 8% (+54: +47 to +61) ▲ | 14% (+53: +46 to +60) ▲ |
| Longhand, search | 16% (+21: +14 to +28) ▲ | 22% (+39: +32 to +47) ▲ | 28% (+34: +26 to +42) ▲ | 32% (+35: +27 to +42) ▲ |
| ripgrep, most words first | 5% (+32: +26 to +38) ▲ | 10% (+51: +45 to +58) ▲ | 12% (+49: +43 to +56) ▲ | 17% (+49: +42 to +57) ▲ |
| ripgrep, newest first | 0% (+37: +31 to +43) ▲ | 0% (+60: +54 to +67) ▲ | 0% (+61: +55 to +68) ▲ | 1% (+66: +60 to +72) ▲ |

The stricter test, 200 characters in a row:

| Tool | One call | With opening, first 4,000 |
|---|---|---|
| Vixi Memory | 59% | 66% |
| Funes | 79% (-20: -26 to -13) ▼ | 72% (-6: -12 to +1) |
| Funes, text only | 81% (-22: -28 to -16) ▼ | 75% (-9: -15 to -3) ▼ |
| MemPalace | 30% (+29: +23 to +36) ▲ | 30% (+37: +29 to +43) ▲ |
| agentmemory | 6% (+54: +47 to +60) ▲ | 6% (+61: +54 to +67) ▲ |
| agentmemory, smart search | 0% (+59: +53 to +66) ▲ | 5% (+61: +55 to +68) ▲ |
| ai-memory | 0% (+59: +53 to +66) ▲ | 9% (+58: +51 to +65) ▲ |
| Longhand | 23% (+36: +28 to +43) ▲ | 13% (+53: +46 to +60) ▲ |
| Longhand, search | 31% (+28: +21 to +35) ▲ | 31% (+35: +27 to +42) ▲ |
| ripgrep, most words first | 16% (+43: +36 to +50) ▲ | 16% (+50: +43 to +57) ▲ |
| ripgrep, newest first | 0% (+59: +52 to +65) ▲ | 0% (+66: +60 to +72) ▲ |

### Main: sharegpt-en

For the same tokens: one default call, its answer cut after the last whole hit that fits. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Up to 500 | Up to 1000 | Up to 2000 | Up to 4000 |
|---|---|---|---|---|
| Vixi Memory | 36% | 97% | 97% | 97% |
| Funes | 30% (+6: -6 to +18) | 79% (+18: +11 to +26) ▲ | 98% (-1: -4 to +2) | 99% (-2: -5 to +0) |
| Funes, text only | 30% (+6: -6 to +18) | 79% (+18: +11 to +26) ▲ | 98% (-1: -4 to +2) | 99% (-2: -5 to +0) |
| MemPalace | 4% (+32: +23 to +42) ▲ | 80% (+17: +10 to +25) ▲ | 94% (+3: -1 to +8) | 97% (+0: -3 to +3) |
| agentmemory | 24% (+12: +1 to +24) ▲ | 72% (+25: +17 to +34) ▲ | 87% (+10: +5 to +16) ▲ | 87% (+10: +5 to +16) ▲ |
| agentmemory, smart search | 12% (+24: +12 to +36) ▲ | 12% (+85: +78 to +92) ▲ | 12% (+85: +78 to +92) ▲ | 12% (+85: +78 to +92) ▲ |
| ai-memory | 0% (+36: +27 to +46) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ |
| Longhand | 0% (+36: +27 to +46) ▲ | 53% (+44: +34 to +54) ▲ | 59% (+38: +27 to +49) ▲ | 61% (+36: +25 to +47) ▲ |
| Longhand, search | 20% (+16: +4 to +28) ▲ | 80% (+17: +9 to +25) ▲ | 91% (+6: +1 to +12) ▲ | 94% (+3: -1 to +8) |
| ripgrep, most words first | 62% (-26: -39 to -13) ▼ | 78% (+19: +11 to +27) ▲ | 87% (+10: +4 to +17) ▲ | 92% (+5: -1 to +11) |
| ripgrep, newest first | 1% (+35: +25 to +45) ▲ | 2% (+95: +90 to +99) ▲ | 2% (+95: +90 to +99) ▲ | 5% (+92: +86 to +97) ▲ |

One default call, cut at the exact token, also in the middle of a hit. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Whole answer | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|---|
| Vixi Memory | 97% | 70% | 97% | 97% | 97% |
| Funes | 99% (-2: -5 to +0) | 85% (-15: -25 to -4) ▼ | 94% (+3: -1 to +8) | 99% (-2: -5 to +0) | 99% (-2: -5 to +0) |
| Funes, text only | 99% (-2: -5 to +0) | 85% (-15: -25 to -4) ▼ | 94% (+3: -1 to +8) | 99% (-2: -5 to +0) | 99% (-2: -5 to +0) |
| MemPalace | 97% (+0: -3 to +3) | 78% (-8: -19 to +3) | 93% (+4: +0 to +9) | 96% (+1: -2 to +5) | 97% (+0: -3 to +3) |
| agentmemory | 87% (+10: +5 to +16) ▲ | 59% (+11: -2 to +24) | 82% (+15: +8 to +22) ▲ | 87% (+10: +5 to +16) ▲ | 87% (+10: +5 to +16) ▲ |
| agentmemory, smart search | 12% (+85: +78 to +92) ▲ | 12% (+58: +46 to +69) ▲ | 12% (+85: +78 to +92) ▲ | 12% (+85: +78 to +92) ▲ | 12% (+85: +78 to +92) ▲ |
| ai-memory | 0% (+97: +93 to +100) ▲ | 0% (+70: +61 to +79) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ |
| Longhand | 61% (+36: +25 to +47) ▲ | 37% (+33: +23 to +43) ▲ | 55% (+42: +32 to +52) ▲ | 60% (+37: +26 to +48) ▲ | 61% (+36: +25 to +47) ▲ |
| Longhand, search | 94% (+3: -1 to +8) | 75% (-5: -17 to +7) | 90% (+7: +2 to +13) ▲ | 92% (+5: +0 to +10) | 94% (+3: -1 to +8) |
| ripgrep, most words first | 92% (+5: -1 to +11) | 71% (-1: -14 to +12) | 81% (+16: +9 to +24) ▲ | 87% (+10: +4 to +17) ▲ | 92% (+5: -1 to +11) |
| ripgrep, newest first | 5% (+92: +86 to +97) ▲ | 2% (+68: +58 to +77) ▲ | 2% (+95: +90 to +99) ▲ | 2% (+95: +90 to +99) ▲ | 5% (+92: +86 to +97) ▲ |

Search, then open hits in their order until 4,000 tokens are read:

| Tool | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|
| Vixi Memory | 70% | 99% | 100% | 100% |
| Funes | 85% (-15: -25 to -4) ▼ | 94% (+5: +1 to +10) ▲ | 99% (+1: +0 to +3) | 99% (+1: +0 to +3) |
| Funes, text only | 85% (-15: -25 to -4) ▼ | 94% (+5: +1 to +10) ▲ | 99% (+1: +0 to +3) | 99% (+1: +0 to +3) |
| MemPalace | 78% (-8: -19 to +3) | 93% (+6: +2 to +11) ▲ | 96% (+4: +1 to +8) ▲ | 97% (+3: +0 to +7) |
| agentmemory | 59% (+11: -2 to +24) | 82% (+17: +10 to +25) ▲ | 87% (+13: +7 to +20) ▲ | 87% (+13: +7 to +20) ▲ |
| agentmemory, smart search | 12% (+58: +46 to +69) ▲ | 12% (+87: +80 to +93) ▲ | 12% (+88: +81 to +94) ▲ | 89% (+11: +5 to +17) ▲ |
| ai-memory | 0% (+70: +61 to +79) ▲ | 0% (+99: +97 to +100) ▲ | 2% (+98: +95 to +100) ▲ | 94% (+6: +2 to +11) ▲ |
| Longhand | 37% (+33: +23 to +43) ▲ | 55% (+44: +34 to +54) ▲ | 60% (+40: +31 to +50) ▲ | 61% (+39: +30 to +49) ▲ |
| Longhand, search | 75% (-5: -17 to +7) | 90% (+9: +4 to +15) ▲ | 92% (+8: +3 to +14) ▲ | 96% (+4: +1 to +8) ▲ |
| ripgrep, most words first | 71% (-1: -14 to +12) | 81% (+18: +10 to +26) ▲ | 87% (+13: +7 to +20) ▲ | 92% (+8: +3 to +14) ▲ |
| ripgrep, newest first | 2% (+68: +58 to +77) ▲ | 2% (+97: +93 to +100) ▲ | 2% (+98: +95 to +100) ▲ | 5% (+95: +90 to +99) ▲ |

The stricter test, 200 characters in a row:

| Tool | One call | With opening, first 4,000 |
|---|---|---|
| Vixi Memory | 97% | 100% |
| Funes | 99% (-2: -5 to +0) | 99% (+1: +0 to +3) |
| Funes, text only | 99% (-2: -5 to +0) | 99% (+1: +0 to +3) |
| MemPalace | 96% (+1: -2 to +5) | 96% (+4: +1 to +8) ▲ |
| agentmemory | 3% (+94: +89 to +98) ▲ | 3% (+97: +93 to +100) ▲ |
| agentmemory, smart search | 0% (+97: +93 to +100) ▲ | 3% (+97: +93 to +100) ▲ |
| ai-memory | 0% (+97: +93 to +100) ▲ | 90% (+10: +5 to +16) ▲ |
| Longhand | 47% (+50: +39 to +61) ▲ | 47% (+53: +43 to +63) ▲ |
| Longhand, search | 94% (+3: -1 to +8) | 96% (+4: +1 to +8) ▲ |
| ripgrep, most words first | 83% (+14: +6 to +22) ▲ | 83% (+17: +10 to +25) ▲ |
| ripgrep, newest first | 4% (+93: +88 to +98) ▲ | 4% (+96: +92 to +99) ▲ |

### Main: swe-chat-pt

For the same tokens: one default call, its answer cut after the last whole hit that fits. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Up to 500 | Up to 1000 | Up to 2000 | Up to 4000 |
|---|---|---|---|---|
| Vixi Memory | 44% | 81% | 83% | 83% |
| Funes | 28% (+17: -6 to +38) | 56% (+25: +3 to +47) ▲ | 72% (+11: -3 to +27) | 89% (-6: -16 to +5) |
| Funes, text only | 33% (+11: -6 to +30) | 50% (+31: +8 to +53) ▲ | 78% (+6: -8 to +19) | 89% (-6: -18 to +8) |
| MemPalace | 8% (+36: +18 to +54) ▲ | 44% (+36: +19 to +54) ▲ | 53% (+31: +19 to +42) ▲ | 58% (+25: +12 to +38) ▲ |
| agentmemory | 25% (+19: -2 to +41) | 50% (+31: +12 to +50) ▲ | 67% (+17: +2 to +33) ▲ | 69% (+14: +0 to +30) |
| agentmemory, smart search | 3% (+42: +27 to +57) ▲ | 3% (+78: +65 to +90) ▲ | 3% (+81: +67 to +93) ▲ | 3% (+81: +67 to +93) ▲ |
| ai-memory | 0% (+44: +29 to +61) ▲ | 0% (+81: +68 to +93) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ |
| Longhand | 0% (+44: +29 to +61) ▲ | 8% (+72: +59 to +86) ▲ | 17% (+67: +50 to +82) ▲ | 25% (+58: +39 to +77) ▲ |
| Longhand, search | 14% (+31: +17 to +47) ▲ | 33% (+47: +24 to +71) ▲ | 42% (+42: +23 to +62) ▲ | 44% (+39: +20 to +59) ▲ |
| ripgrep, most words first | 6% (+39: +21 to +58) ▲ | 14% (+67: +44 to +88) ▲ | 19% (+64: +46 to +82) ▲ | 33% (+50: +33 to +68) ▲ |
| ripgrep, newest first | 0% (+44: +29 to +61) ▲ | 0% (+81: +68 to +93) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ |

One default call, cut at the exact token, also in the middle of a hit. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Whole answer | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|---|
| Vixi Memory | 83% | 64% | 83% | 83% | 83% |
| Funes | 89% (-6: -16 to +5) | 64% (+0: -21 to +20) | 75% (+8: -3 to +19) | 83% (+0: -8 to +8) | 89% (-6: -16 to +5) |
| Funes, text only | 92% (-8: -20 to +3) | 69% (-6: -24 to +14) | 81% (+3: -9 to +15) | 83% (+0: -14 to +13) | 92% (-8: -20 to +3) |
| MemPalace | 58% (+25: +12 to +38) ▲ | 39% (+25: +6 to +45) ▲ | 53% (+31: +19 to +42) ▲ | 53% (+31: +19 to +42) ▲ | 58% (+25: +12 to +38) ▲ |
| agentmemory | 69% (+14: +0 to +30) | 42% (+22: -5 to +50) | 56% (+28: +11 to +45) ▲ | 67% (+17: +2 to +33) ▲ | 69% (+14: +0 to +30) |
| agentmemory, smart search | 3% (+81: +67 to +93) ▲ | 3% (+61: +44 to +79) ▲ | 3% (+81: +67 to +93) ▲ | 3% (+81: +67 to +93) ▲ | 3% (+81: +67 to +93) ▲ |
| ai-memory | 0% (+83: +70 to +95) ▲ | 0% (+64: +46 to +82) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ |
| Longhand | 53% (+31: +11 to +50) ▲ | 14% (+50: +31 to +70) ▲ | 17% (+67: +50 to +82) ▲ | 19% (+64: +47 to +81) ▲ | 28% (+56: +33 to +76) ▲ |
| Longhand, search | 47% (+36: +15 to +57) ▲ | 25% (+39: +18 to +60) ▲ | 36% (+47: +26 to +69) ▲ | 44% (+39: +20 to +59) ▲ | 47% (+36: +15 to +57) ▲ |
| ripgrep, most words first | 33% (+50: +33 to +68) ▲ | 6% (+58: +39 to +79) ▲ | 17% (+67: +49 to +85) ▲ | 22% (+61: +43 to +79) ▲ | 33% (+50: +33 to +68) ▲ |
| ripgrep, newest first | 0% (+83: +70 to +95) ▲ | 0% (+64: +46 to +82) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ |

Search, then open hits in their order until 4,000 tokens are read:

| Tool | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|
| Vixi Memory | 64% | 83% | 86% | 94% |
| Funes | 64% (+0: -21 to +20) | 75% (+8: -3 to +19) | 83% (+3: -6 to +12) | 89% (+6: -5 to +16) |
| Funes, text only | 69% (-6: -24 to +14) | 81% (+3: -9 to +15) | 83% (+3: -12 to +17) | 92% (+3: -6 to +12) |
| MemPalace | 39% (+25: +6 to +45) ▲ | 53% (+31: +19 to +42) ▲ | 53% (+33: +20 to +46) ▲ | 58% (+36: +19 to +52) ▲ |
| agentmemory | 42% (+22: -5 to +50) | 56% (+28: +11 to +45) ▲ | 67% (+19: +3 to +38) ▲ | 69% (+25: +10 to +42) ▲ |
| agentmemory, smart search | 3% (+61: +44 to +79) ▲ | 3% (+81: +67 to +93) ▲ | 3% (+83: +69 to +95) ▲ | 67% (+28: +13 to +44) ▲ |
| ai-memory | 0% (+64: +46 to +82) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+86: +72 to +97) ▲ | 19% (+75: +60 to +89) ▲ |
| Longhand | 14% (+50: +31 to +70) ▲ | 17% (+67: +50 to +82) ▲ | 19% (+67: +50 to +82) ▲ | 28% (+67: +47 to +83) ▲ |
| Longhand, search | 25% (+39: +18 to +60) ▲ | 36% (+47: +26 to +69) ▲ | 44% (+42: +21 to +63) ▲ | 50% (+44: +24 to +64) ▲ |
| ripgrep, most words first | 6% (+58: +39 to +79) ▲ | 17% (+67: +49 to +85) ▲ | 22% (+64: +46 to +81) ▲ | 33% (+61: +41 to +80) ▲ |
| ripgrep, newest first | 0% (+64: +46 to +82) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+86: +72 to +97) ▲ | 0% (+94: +82 to +100) ▲ |

The stricter test, 200 characters in a row:

| Tool | One call | With opening, first 4,000 |
|---|---|---|
| Vixi Memory | 83% | 94% |
| Funes | 89% (-6: -16 to +5) | 89% (+6: -5 to +16) |
| Funes, text only | 92% (-8: -20 to +3) | 92% (+3: -6 to +12) |
| MemPalace | 47% (+36: +23 to +52) ▲ | 47% (+47: +31 to +64) ▲ |
| agentmemory | 47% (+36: +17 to +57) ▲ | 47% (+47: +29 to +67) ▲ |
| agentmemory, smart search | 0% (+83: +70 to +95) ▲ | 47% (+47: +29 to +67) ▲ |
| ai-memory | 0% (+83: +70 to +95) ▲ | 19% (+75: +60 to +89) ▲ |
| Longhand | 50% (+33: +14 to +53) ▲ | 25% (+69: +49 to +87) ▲ |
| Longhand, search | 47% (+36: +15 to +57) ▲ | 50% (+44: +24 to +64) ▲ |
| ripgrep, most words first | 19% (+64: +50 to +78) ▲ | 19% (+75: +60 to +89) ▲ |
| ripgrep, newest first | 0% (+83: +70 to +95) ▲ | 0% (+94: +82 to +100) ▲ |

### Other settings: funes-memory

For the same tokens: one default call, its answer cut after the last whole hit that fits. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Up to 500 | Up to 1000 | Up to 2000 | Up to 4000 |
|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 6% (+12: +8 to +17) ▲ | 20% (+40: +34 to +47) ▲ | 44% (+17: +10 to +23) ▲ | 77% (-16: -21 to -12) ▼ |
| Vixi Memory before tuning | 30% (-12: -18 to -6) ▼ | 63% (-3: -8 to +3) | 63% (-3: -8 to +2) | 63% (-3: -8 to +2) |
| agentmemory with local embeddings | 11% (+7: +1 to +13) ▲ | 20% (+40: +33 to +46) ▲ | 28% (+33: +27 to +39) ▲ | 31% (+30: +23 to +36) ▲ |
| ai-memory with multilingual-e5-small | 0% (+18: +13 to +23) ▲ | 0% (+60: +53 to +66) ▲ | 0% (+60: +54 to +67) ▲ | 0% (+60: +54 to +67) ▲ |

One default call, cut at the exact token, also in the middle of a hit. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Whole answer | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 77% (-16: -21 to -12) ▼ | 9% (+28: +22 to +34) ▲ | 27% (+34: +27 to +40) ▲ | 50% (+11: +5 to +16) ▲ | 77% (-16: -21 to -12) ▼ |
| Vixi Memory before tuning | 63% (-3: -8 to +2) | 36% (+1: -6 to +8) | 63% (-2: -7 to +3) | 63% (-3: -8 to +2) | 63% (-3: -8 to +2) |
| agentmemory with local embeddings | 31% (+30: +23 to +36) ▲ | 13% (+24: +17 to +30) ▲ | 23% (+38: +32 to +44) ▲ | 29% (+32: +26 to +38) ▲ | 31% (+30: +23 to +36) ▲ |
| ai-memory with multilingual-e5-small | 0% (+60: +54 to +67) ▲ | 0% (+37: +31 to +43) ▲ | 0% (+60: +54 to +67) ▲ | 0% (+60: +54 to +67) ▲ | 0% (+60: +54 to +67) ▲ |

Search, then open hits in their order until 4,000 tokens are read:

| Tool | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 9% (+28: +22 to +34) ▲ | 27% (+34: +27 to +40) ▲ | 50% (+11: +6 to +17) ▲ | 77% (-11: -16 to -6) ▼ |
| Vixi Memory before tuning | 36% (+1: -6 to +8) | 63% (-2: -7 to +3) | 64% (-2: -7 to +3) | 67% (-0: -6 to +5) |
| agentmemory with local embeddings | 13% (+24: +17 to +30) ▲ | 23% (+38: +32 to +44) ▲ | 29% (+33: +27 to +39) ▲ | 31% (+36: +29 to +43) ▲ |
| ai-memory with multilingual-e5-small | 0% (+37: +31 to +43) ▲ | 0% (+60: +54 to +67) ▲ | 0% (+61: +55 to +68) ▲ | 11% (+56: +48 to +63) ▲ |

The stricter test, 200 characters in a row:

| Tool | One call | With opening, first 4,000 |
|---|---|---|
| Vixi Memory, budget 4,000 | 76% (-17: -21 to -13) ▼ | 77% (-10: -15 to -5) ▼ |
| Vixi Memory before tuning | 60% (-1: -6 to +5) | 66% (+0: -5 to +6) |
| agentmemory with local embeddings | 9% (+51: +44 to +57) ▲ | 9% (+58: +52 to +64) ▲ |
| ai-memory with multilingual-e5-small | 0% (+59: +52 to +65) ▲ | 9% (+57: +50 to +64) ▲ |

### Other settings: sharegpt-en

For the same tokens: one default call, its answer cut after the last whole hit that fits. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Up to 500 | Up to 1000 | Up to 2000 | Up to 4000 |
|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 32% (+4: +0 to +9) | 86% (+11: +5 to +17) ▲ | 97% (+0: +0 to +0) | 97% (+0: +0 to +0) |
| Vixi Memory before tuning | 87% (-51: -61 to -41) ▼ | 91% (+6: +2 to +11) ▲ | 91% (+6: +2 to +11) ▲ | 91% (+6: +2 to +11) ▲ |
| MemPalace with EmbeddingGemma | 2% (+34: +24 to +44) ▲ | 77% (+20: +13 to +28) ▲ | 95% (+2: -3 to +7) | 97% (+0: -4 to +4) |
| agentmemory with local embeddings | 43% (-7: -20 to +7) | 76% (+21: +13 to +29) ▲ | 86% (+11: +5 to +18) ▲ | 89% (+8: +2 to +14) ▲ |
| ai-memory with multilingual-e5-small | 0% (+36: +27 to +46) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ |

One default call, cut at the exact token, also in the middle of a hit. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Whole answer | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 97% (+0: +0 to +0) | 60% (+10: +5 to +16) ▲ | 93% (+4: +1 to +8) ▲ | 97% (+0: +0 to +0) | 97% (+0: +0 to +0) |
| Vixi Memory before tuning | 91% (+6: +2 to +11) ▲ | 89% (-19: -29 to -10) ▼ | 91% (+6: +2 to +11) ▲ | 91% (+6: +2 to +11) ▲ | 91% (+6: +2 to +11) ▲ |
| MemPalace with EmbeddingGemma | 97% (+0: -4 to +4) | 75% (-5: -16 to +6) | 90% (+7: +2 to +12) ▲ | 96% (+1: -3 to +5) | 97% (+0: -4 to +4) |
| agentmemory with local embeddings | 89% (+8: +2 to +14) ▲ | 65% (+5: -7 to +17) | 84% (+13: +6 to +20) ▲ | 87% (+10: +4 to +17) ▲ | 89% (+8: +2 to +14) ▲ |
| ai-memory with multilingual-e5-small | 0% (+97: +93 to +100) ▲ | 0% (+70: +61 to +79) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ | 0% (+97: +93 to +100) ▲ |

Search, then open hits in their order until 4,000 tokens are read:

| Tool | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 60% (+10: +5 to +16) ▲ | 95% (+4: +1 to +8) ▲ | 99% (+1: +0 to +3) | 99% (+1: +0 to +3) |
| Vixi Memory before tuning | 91% (-21: -30 to -12) ▼ | 97% (+2: +0 to +5) | 98% (+2: +0 to +5) | 99% (+1: +0 to +3) |
| MemPalace with EmbeddingGemma | 75% (-5: -16 to +6) | 90% (+9: +4 to +15) ▲ | 96% (+4: +1 to +8) ▲ | 97% (+3: +0 to +7) |
| agentmemory with local embeddings | 65% (+5: -7 to +17) | 84% (+15: +8 to +22) ▲ | 87% (+13: +7 to +20) ▲ | 89% (+11: +5 to +17) ▲ |
| ai-memory with multilingual-e5-small | 0% (+70: +61 to +79) ▲ | 0% (+99: +97 to +100) ▲ | 3% (+97: +93 to +100) ▲ | 99% (+1: +0 to +3) |

The stricter test, 200 characters in a row:

| Tool | One call | With opening, first 4,000 |
|---|---|---|
| Vixi Memory, budget 4,000 | 97% (+0: +0 to +0) | 99% (+1: +0 to +3) |
| Vixi Memory before tuning | 88% (+9: +4 to +15) ▲ | 99% (+1: +0 to +3) |
| MemPalace with EmbeddingGemma | 97% (+0: -4 to +4) | 97% (+3: +0 to +7) |
| agentmemory with local embeddings | 4% (+93: +87 to +98) ▲ | 4% (+96: +92 to +99) ▲ |
| ai-memory with multilingual-e5-small | 0% (+97: +93 to +100) ▲ | 95% (+5: +1 to +10) ▲ |

### Other settings: swe-chat-pt

For the same tokens: one default call, its answer cut after the last whole hit that fits. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Up to 500 | Up to 1000 | Up to 2000 | Up to 4000 |
|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 19% (+25: +12 to +39) ▲ | 39% (+42: +21 to +62) ▲ | 69% (+14: -3 to +30) | 89% (-6: -13 to +0) |
| Vixi Memory before tuning | 44% (+0: -22 to +21) | 81% (+0: -13 to +14) | 81% (+3: -9 to +15) | 81% (+3: -9 to +15) |
| MemPalace with EmbeddingGemma | 0% (+44: +29 to +61) ▲ | 47% (+33: +15 to +52) ▲ | 61% (+22: +6 to +38) ▲ | 64% (+19: +3 to +34) ▲ |
| agentmemory with local embeddings | 31% (+14: -5 to +33) | 42% (+39: +23 to +56) ▲ | 53% (+31: +11 to +50) ▲ | 56% (+28: +8 to +46) ▲ |
| ai-memory with multilingual-e5-small | 0% (+44: +29 to +61) ▲ | 0% (+81: +68 to +93) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ |

One default call, cut at the exact token, also in the middle of a hit. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.

| Tool | Whole answer | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 89% (-6: -13 to +0) | 22% (+42: +26 to +59) ▲ | 44% (+39: +15 to +62) ▲ | 72% (+11: -3 to +26) | 89% (-6: -13 to +0) |
| Vixi Memory before tuning | 81% (+3: -9 to +15) | 47% (+17: -8 to +41) | 81% (+3: -9 to +15) | 81% (+3: -9 to +15) | 81% (+3: -9 to +15) |
| MemPalace with EmbeddingGemma | 64% (+19: +3 to +34) ▲ | 39% (+25: +3 to +50) ▲ | 58% (+25: +8 to +42) ▲ | 61% (+22: +6 to +38) ▲ | 64% (+19: +3 to +34) ▲ |
| agentmemory with local embeddings | 56% (+28: +8 to +46) ▲ | 33% (+31: +8 to +55) ▲ | 47% (+36: +19 to +53) ▲ | 56% (+28: +8 to +46) ▲ | 56% (+28: +8 to +46) ▲ |
| ai-memory with multilingual-e5-small | 0% (+83: +70 to +95) ▲ | 0% (+64: +46 to +82) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+83: +70 to +95) ▲ |

Search, then open hits in their order until 4,000 tokens are read:

| Tool | First 500 | First 1000 | First 2000 | First 4000 |
|---|---|---|---|---|
| Vixi Memory, budget 4,000 | 22% (+42: +26 to +59) ▲ | 44% (+39: +15 to +62) ▲ | 72% (+14: +0 to +29) | 94% (+0: +0 to +0) |
| Vixi Memory before tuning | 47% (+17: -8 to +41) | 81% (+3: -9 to +15) | 86% (+0: -14 to +13) | 92% (+3: +0 to +9) |
| MemPalace with EmbeddingGemma | 39% (+25: +3 to +50) ▲ | 58% (+25: +8 to +42) ▲ | 61% (+25: +6 to +42) ▲ | 64% (+31: +16 to +46) ▲ |
| agentmemory with local embeddings | 33% (+31: +8 to +55) ▲ | 47% (+36: +19 to +53) ▲ | 56% (+31: +10 to +50) ▲ | 56% (+39: +22 to +56) ▲ |
| ai-memory with multilingual-e5-small | 0% (+64: +46 to +82) ▲ | 0% (+83: +70 to +95) ▲ | 0% (+86: +72 to +97) ▲ | 25% (+69: +53 to +84) ▲ |

The stricter test, 200 characters in a row:

| Tool | One call | With opening, first 4,000 |
|---|---|---|
| Vixi Memory, budget 4,000 | 89% (-6: -13 to +0) | 94% (+0: +0 to +0) |
| Vixi Memory before tuning | 78% (+6: -8 to +19) | 92% (+3: +0 to +9) |
| MemPalace with EmbeddingGemma | 56% (+28: +11 to +45) ▲ | 56% (+39: +24 to +56) ▲ |
| agentmemory with local embeddings | 44% (+39: +17 to +60) ▲ | 44% (+50: +30 to +69) ▲ |
| ai-memory with multilingual-e5-small | 0% (+83: +70 to +95) ▲ | 22% (+72: +57 to +86) ▲ |

### How long the hits are

An answer whose first hit is longer than the limit counts as nothing found there.

| Tool | funes-memory: tokens to the end of the first hit / hits, medians over all 240 questions | sharegpt-en: tokens to the end of the first hit / hits, medians over all 100 questions | swe-chat-pt: tokens to the end of the first hit / hits, medians over all 36 questions |
|---|---|---|---|
| Vixi Memory | 166 / 5 | 108 / 5 | 146 / 6 |
| Funes | 754 / 8 | 304 / 8 | 488 / 8 |
| Funes, text only | 776 / 8 | 304 / 8 | 312 / 8 |
| MemPalace | 604 / 5 | 584 / 5 | 570 / 5 |
| agentmemory | 401 / 10 | 339 / 10 | 353 / 10 |
| agentmemory, smart search | 125 / 20 | 119 / 20 | 106 / 20 |
| ai-memory | 208 / 10 | 228 / 10 | 231 / 10 |
| Longhand | 812 / 6 | 799 / 5 | 918 / 5 |
| Longhand, search | 206 / 10 | 164 / 10 | 198 / 10 |
| ripgrep, most words first | 398 / 11 | 347 / 14 | 388 / 11 |
| ripgrep, newest first | 173 / 18 | 155 / 22 | 359 / 20 |
| Vixi Memory, budget 4,000 | 179 / 20 | 115 / 6 | 149 / 19 |
| Vixi Memory before tuning | 153 / 7 | 100 / 3 | 126 / 8 |
| MemPalace with EmbeddingGemma | – | 588 / 5 | 614 / 5 |
| agentmemory with local embeddings | 398 / 10 | 380 / 10 | 363 / 10 |
| ai-memory with multilingual-e5-small | 208 / 10 | 229 / 10 | 228 / 10 |

### The right session named

In one default call, by tools that show session ids. An agent could read on from there.

| Tool | funes-memory | sharegpt-en | swe-chat-pt |
|---|---|---|---|
| Funes | 94% | 99% | 97% |
| Funes, text only | 93% | 99% | 100% |
| MemPalace | 80% | 99% | 83% |
| agentmemory | 90% | 100% | 97% |
| agentmemory, smart search | 90% | 100% | 97% |
| ai-memory | 72% | 99% | 89% |
| Longhand | 69% | 75% | 78% |
| Longhand, search | 82% | 97% | 92% |
| ripgrep, most words first | 51% | 100% | 67% |
| ripgrep, newest first | 2% | 6% | 3% |
| Vixi Memory, budget 4,000 | 1% | 0% | 0% |
| MemPalace with EmbeddingGemma | – | 99% | 94% |
| agentmemory with local embeddings | 89% | 100% | 97% |
| ai-memory with multilingual-e5-small | 76% | 100% | 97% |

### Tokens

| Tool | funes-memory: tokens an answer, median / p95 over all 240 questions | sharegpt-en: tokens an answer, median / p95 over all 100 questions | swe-chat-pt: tokens an answer, median / p95 over all 36 questions | Tools | Tokens in every session |
|---|---|---|---|---|---|
| Vixi Memory | 966 / 1,002 | 910 / 1,002 | 994 / 1,051 | 5 | 634 |
| Funes | 5,336 / 9,325 | 3,256 / 4,890 | 4,386 / 9,580 | 6 | 2,724 |
| Funes, text only | 5,654 / 19,396 | 3,256 / 4,890 | 4,374 / 10,287 | 6 | 2,724 |
| MemPalace | 2,705 / 2,907 | 2,505 / 2,769 | 2,454 / 2,977 | 47 | 9,138 |
| agentmemory | 3,777 / 4,119 | 3,360 / 3,530 | 3,520 / 3,984 | 48 | 6,320 |
| agentmemory, smart search | 2,286 / 2,366 | 2,234 / 2,287 | 2,149 / 2,199 | 48 | 6,320 |
| ai-memory | 1,952 / 2,161 | 1,918 / 2,202 | 2,232 / 2,300 | 27 | 29,439 |
| Longhand | 4,876 / 5,111 | 4,100 / 4,527 | 5,116 / 5,346 | 13 | 3,421 |
| Longhand, search | 3,285 / 3,873 | 2,996 / 3,648 | 2,458 / 4,243 | 13 | 3,421 |
| ripgrep, most words first | 4,000 / 4,000 | 4,000 / 4,000 | 4,000 / 4,000 | 0 | 0 |
| ripgrep, newest first | 4,000 / 4,000 | 4,000 / 4,000 | 4,000 / 4,000 | 0 | 0 |
| Vixi Memory, budget 4,000 | 3,255 / 3,978 | 985 / 1,856 | 2,782 / 3,703 | 5 | 634 |
| Vixi Memory before tuning | 954 / 1,027 | 303 / 615 | 966 / 1,056 | 5 | 599 |
| MemPalace with EmbeddingGemma | – | 2,552 / 2,757 | 2,752 / 3,145 | 47 | 9,138 |
| agentmemory with local embeddings | 3,515 / 3,945 | 3,344 / 3,500 | 3,226 / 3,530 | 48 | 6,320 |
| ai-memory with multilingual-e5-small | 1,990 / 2,190 | 1,868 / 2,211 | 2,202 / 2,249 | 27 | 29,439 |

### Questions about something else

| Tool | funes-memory | sharegpt-en | swe-chat-pt |
|---|---|---|---|
| Vixi Memory | 60 of 100, 39 more with a warning; else 570 tokens | 70 of 100, 30 more with a warning; else 422 tokens | 46 of 100, 54 more with a warning; else 556 tokens |
| Funes | 0 of 100; else 5,838 tokens | 0 of 100; else 3,874 tokens | 0 of 100; else 7,695 tokens |
| Funes, text only | 0 of 100; else 5,144 tokens | 0 of 100; else 3,874 tokens | 0 of 100; else 8,284 tokens |
| MemPalace | 0 of 100; else 2,794 tokens | 0 of 100; else 2,366 tokens | 0 of 100; else 2,744 tokens |
| agentmemory | 0 of 100; else 3,576 tokens | 0 of 100; else 3,370 tokens | 0 of 100; else 3,626 tokens |
| agentmemory, smart search | 0 of 100; else 2,282 tokens | 0 of 100; else 2,228 tokens | 0 of 100; else 2,258 tokens |
| ai-memory | 0 of 100; else 1,934 tokens | 0 of 100; else 1,690 tokens | 0 of 100; else 1,980 tokens |
| Longhand | 0 of 100; else 4,236 tokens | 0 of 100; else 4,145 tokens | 0 of 100; else 4,405 tokens |
| Longhand, search | 0 of 100; else 3,051 tokens | 0 of 100; else 2,633 tokens | 0 of 100; else 2,946 tokens |
| ripgrep, most words first | 0 of 100; else 4,000 tokens | 0 of 100; else 4,000 tokens | 0 of 100; else 4,000 tokens |
| ripgrep, newest first | 0 of 100; else 4,000 tokens | 0 of 100; else 4,000 tokens | 0 of 100; else 4,000 tokens |
| Vixi Memory, budget 4,000 | 60 of 100, 39 more with a warning; else 570 tokens | 70 of 100, 30 more with a warning; else 422 tokens | 46 of 100, 54 more with a warning; else 556 tokens |
| Vixi Memory before tuning | 93 of 100; else 161 tokens | 98 of 100; else 150 tokens | 95 of 100; else 188 tokens |
| MemPalace with EmbeddingGemma | – | 0 of 100; else 2,434 tokens | – |
| agentmemory with local embeddings | 0 of 100; else 3,668 tokens | 0 of 100; else 3,324 tokens | 0 of 100; else 3,640 tokens |
| ai-memory with multilingual-e5-small | 0 of 100; else 1,976 tokens | 0 of 100; else 1,672 tokens | 0 of 100; else 1,916 tokens |

### Time, disk, memory

| Tool | Set | ms a question, median of 3 repeats | ms p95 | Seconds to take in | MB on disk | MB memory 5 seconds later | MB memory answering | Load of the Mac |
|---|---|---|---|---|---|---|---|---|
| Vixi Memory | funes-memory | 122 / 123 / 124 | 142 | – | – | 974 | 980 | 4 / 4 / 4 |
| Vixi Memory | sharegpt-en | 118 / 119 / 119 | 148 | 31 / 31 / 31 | 19 | 969 | 978 | 4 / 4 / 4 |
| Vixi Memory | swe-chat-pt | 123 / 119 / 121 | 160 | – | – | 941 | 941 | 4 / 3 / 3 |
| Funes | funes-memory | 130 / 128 / 128 | 142 | – | – | 1,309 | 1,309 | 3 / 3 / 2 |
| Funes | sharegpt-en | 83 / 81 / 81 | 91 | 20 / 20 / 21 | 331 | 1,040 | 1,040 | 2 / 3 / 3 |
| Funes | swe-chat-pt | 122 / 123 / 122 | 239 | – | – | 1,794 | 1,794 | 3 / 3 / 3 |
| Funes, text only | funes-memory | 92 / 91 / 91 | 208 | – | – | 1,310 | 1,309 | 5 / 4 / 4 |
| Funes, text only | sharegpt-en | 77 / 78 / 77 | 86 | – | – | 1,258 | 1,258 | 4 / 4 / 4 |
| Funes, text only | swe-chat-pt | 86 / 92 / 95 | 228 | – | – | 2,031 | 2,031 | 4 / 4 / 5 |
| MemPalace | funes-memory | 10 / 10 / 10 | 13 | – | – | 424 | 422 | 4 / 4 / 4 |
| MemPalace | sharegpt-en | 10 / 10 / 10 | 11 | 102 / 104 / 111 | 91 | 375 | 373 | 4 / 4 / 4 |
| MemPalace | swe-chat-pt | 10 / 10 / 10 | 11 | – | – | 417 | 413 | 4 / 4 / 4 |
| agentmemory | funes-memory | 16 / 17 / 14 | 27 | – | – | 1,345 | 1,340 | 3 / 2 / 3 |
| agentmemory | sharegpt-en | 6 / 6 / 5 | 7 | 14 / 14 / 14 | 48 | 714 | 699 | 3 / 3 / 3 |
| agentmemory | swe-chat-pt | 18 / 18 / 17 | 28 | – | – | 1,211 | 1,211 | 4 / 4 / 4 |
| agentmemory, smart search | funes-memory | 14 / 14 / 15 | 26 | – | – | 1,365 | 1,363 | 6 / 6 / 6 |
| agentmemory, smart search | sharegpt-en | 8 / 5 / 5 | 7 | – | – | 708 | 697 | 6 / 6 / 5 |
| agentmemory, smart search | swe-chat-pt | 17 / 16 / 17 | 24 | – | – | 1,243 | 1,242 | 4 / 4 / 4 |
| ai-memory | funes-memory | 33 / 31 / 30 | 52 | – | – | 386 | 379 | 4 / 4 / 3 |
| ai-memory | sharegpt-en | 22 / 21 / 21 | 25 | 312 / 316 / 311 | 140 | 367 | 367 | 4 / 3 / 3 |
| ai-memory | swe-chat-pt | 38 / 37 / 36 | 47 | – | – | 371 | 362 | 4 / 4 / 4 |
| Longhand | funes-memory | 147 / 166 / 154 | 244 | – | – | 456 | 1,257 | 4 / 5 / 6 |
| Longhand | sharegpt-en | 114 / 111 / 112 | 1109 | 122 / 122 / 120 | 128 | 381 | 516 | 8 / 7 / 8 |
| Longhand | swe-chat-pt | 154 / 146 / 144 | 249 | – | – | 456 | 1,138 | 7 / 7 / 8 |
| Longhand, search | funes-memory | 27 / 29 / 27 | 122 | – | – | 428 | 1,619 | 3 / 4 / 4 |
| Longhand, search | sharegpt-en | 21 / 18 / 19 | 38 | – | – | 368 | 501 | 6 / 5 / 5 |
| Longhand, search | swe-chat-pt | 24 / 28 / 23 | 128 | – | – | 428 | 1,420 | 4 / 6 / 7 |
| ripgrep, most words first | funes-memory | 481 / 486 / 474 | 1509 | – | – | 0 | 0 | 6 / 6 / 4 |
| ripgrep, most words first | sharegpt-en | 51 / 52 / 54 | 67 | – | – | 0 | 0 | 5 / 5 / 6 |
| ripgrep, most words first | swe-chat-pt | 1652 / 1644 / 1647 | 2101 | – | – | 0 | 0 | 5 / 3 / 3 |
| ripgrep, newest first | funes-memory | 480 / 482 / 478 | 1495 | – | – | 0 | 0 | 3 / 2 / 2 |
| ripgrep, newest first | sharegpt-en | 51 / 50 / 50 | 65 | – | – | 0 | 0 | 2 / 2 / 2 |
| ripgrep, newest first | swe-chat-pt | 1617 / 1629 / 1629 | 2080 | – | – | 0 | 0 | 3 / 2 / 2 |
| Vixi Memory, budget 4,000 | funes-memory | 122 / 123 / 122 | 146 | – | – | 965 | 970 | 3 / 3 / 3 |
| Vixi Memory, budget 4,000 | sharegpt-en | 118 / 120 / 119 | 143 | – | – | 961 | 970 | 3 / 4 / 4 |
| Vixi Memory, budget 4,000 | swe-chat-pt | 123 / 124 / 119 | 160 | – | – | 948 | 954 | 3 / 4 / 4 |

### Connections to other computers

With the models already there and nothing cut off.

| Tool | Set | While storing | While searching |
|---|---|---|---|
| Vixi Memory | sharegpt-en | no | no |
| Funes | sharegpt-en | yes: huggingface.co (refused by us) | no |
| MemPalace | sharegpt-en | no | no |
| agentmemory | sharegpt-en | yes: iii → 172.64.80.1:443, iii → api.workers.iii.dev:443 | no |
| ai-memory | sharegpt-en | no | no |
| Longhand | sharegpt-en | yes: pypi.org | no |
