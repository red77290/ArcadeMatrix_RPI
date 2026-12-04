import os
import glob
import struct
import io
import time
import logging
import json
import colorsys
from PIL import Image, ImageFile
ImageFile.LOAD_TRUNCATED_IMAGES = True


TRANSPARENT_COLOR_565 = 0x0000

def rgb888_to_rgb565(r, g, b):
    return ((r & 0xF8) << 8) | ((g & 0xFC) << 3) | (b >> 3)

def find_file_case_insensitive(directory, target_path):
    target_path = target_path.replace('\\', '/')
    parts = target_path.split('/')
    curr_dir = directory
    for part in parts:
        if not os.path.isdir(curr_dir): return None
        found = False
        for entry in os.listdir(curr_dir):
            if entry.lower() == part.lower():
                curr_dir = os.path.join(curr_dir, entry)
                found = True
                break
        if not found: return None
    return curr_dir

class DefParser:
    """
    Parser for MUGEN character .def definition files.
    Extracts the official .sff sprite file, .air animation file, .cns/.st state files,
    pal.defaults, and all pal1..pal12 color palettes.
    """
    def __init__(self, char_dir):
        self.char_dir = char_dir
        self.name = os.path.basename(char_dir)
        self.display_name = ""
        self.author = ""
        self.pal_defaults = []
        self.sff_file = None
        self.air_file = None
        self.cns_files = []
        self.palettes = {}  # slot_int (1..12) -> absolute_path
        self.all_def_palettes = []  # ordered list of (slot_int, absolute_path)
        self.def_path = None
        self.parse()

    def parse(self):
        char_name = os.path.basename(self.char_dir)
        candidate_defs = glob.glob(os.path.join(self.char_dir, "*.def")) + glob.glob(os.path.join(self.char_dir, "*.DEF"))
        if not candidate_defs:
            return

        def score_def(p):
            base = os.path.splitext(os.path.basename(p))[0].lower()
            if base == char_name.lower(): return 0
            if any(k in base for k in ['intro', 'select', 'menu', 'opt', 'cursor', 'stage', 'ending']): return 99
            if any(base.endswith(suf) for suf in ['_ex', '_boss', '_ai', '_normal', '-ex']): return 40
            return 10

        candidate_defs.sort(key=score_def)
        self.def_path = candidate_defs[0]

        try:
            with open(self.def_path, 'r', errors='ignore') as f:
                lines = f.readlines()
        except:
            return

        current_section = None
        for line in lines:
            line = line.split(';')[0].strip()
            if not line: continue
            
            if line.startswith('[') and line.endswith(']'):
                current_section = line[1:-1].strip().lower()
                continue

            if '=' in line:
                k, v = [x.strip() for x in line.split('=', 1)]
                k = k.lower()
                v = v.split(';')[0].strip().replace('"', '').replace("'", "")
                
                if current_section == 'info':
                    if k == 'name': self.name = v
                    elif k == 'displayname': self.display_name = v
                    elif k == 'author': self.author = v
                    elif k == 'pal.defaults':
                        try:
                            self.pal_defaults = [int(p.strip()) for p in v.split(',') if p.strip().isdigit()]
                        except: pass
                elif current_section == 'files':
                    if k in ('sprite', 'sff'):
                        p = find_file_case_insensitive(self.char_dir, v)
                        if p and os.path.isfile(p): self.sff_file = p
                    elif k in ('anim', 'air'):
                        p = find_file_case_insensitive(self.char_dir, v)
                        if p and os.path.isfile(p): self.air_file = p
                    elif k == 'cns' or k.startswith('st'):
                        p = find_file_case_insensitive(self.char_dir, v)
                        if p and os.path.isfile(p) and p not in self.cns_files:
                            self.cns_files.append(p)
                    elif k.startswith('pal'):
                        slot_str = k[3:].strip()
                        if slot_str.isdigit():
                            p = find_file_case_insensitive(self.char_dir, v)
                            if p and os.path.isfile(p):
                                slot_num = int(slot_str)
                                self.palettes[slot_num] = p
                                if (slot_num, p) not in self.all_def_palettes:
                                    self.all_def_palettes.append((slot_num, p))

class CnsParser:
    """
    Parser for MUGEN .cns and .st state files.
    Extracts physical dimensions ([Size] head.pos, xscale, yscale)
    and state animation mappings ([Statedef <id>] anim = ... and ChangeAnim).
    """
    def __init__(self, cns_paths):
        self.cns_paths = cns_paths if isinstance(cns_paths, list) else [cns_paths]
        self.xscale = 1.0
        self.yscale = 1.0
        self.head_pos = None  # (x, y) e.g. (-5, -90)
        self.mid_pos = None
        self.height = None
        self.state_anims = {}   # state_id -> list of primary character anim_ids
        self.state_explods = {} # state_id -> list of explod/FX anim_ids
        self.parse()

    def parse(self):
        for path in self.cns_paths:
            if not path or not os.path.isfile(path):
                continue
            try:
                with open(path, 'r', errors='ignore') as f:
                    lines = f.readlines()
            except:
                continue

            current_section = ""
            current_state = None
            current_state_type = None

            for line in lines:
                line = line.split(';')[0].strip()
                if not line:
                    continue

                if line.startswith('[') and line.endswith(']'):
                    sec = line[1:-1].strip()
                    current_section = sec.lower()
                    
                    if current_section.startswith('statedef'):
                        parts = current_section.split()
                        if len(parts) >= 2:
                            num_str = parts[1].split(',')[0].strip()
                            if num_str.lstrip('-').isdigit():
                                current_state = int(num_str)
                                current_state_type = 'statedef'
                                if current_state not in self.state_anims:
                                    self.state_anims[current_state] = []
                            else:
                                current_state = None
                        else:
                            current_state = None
                    elif current_section.startswith('state '):
                        current_state_type = 'state'
                    else:
                        current_state = None
                        current_state_type = None
                    continue

                if '=' in line:
                    k, v = [x.strip() for x in line.split('=', 1)]
                    k = k.lower()
                    v = v.split(';')[0].strip().replace('"', '').replace("'", "")

                    if current_section == 'size':
                        if k == 'xscale':
                            try: self.xscale = float(v)
                            except: pass
                        elif k == 'yscale':
                            try: self.yscale = float(v)
                            except: pass
                        elif k == 'height':
                            try: self.height = int(float(v))
                            except: pass
                        elif k == 'head.pos':
                            try:
                                coords = [int(float(c.strip())) for c in v.split(',') if c.strip().lstrip('-').isdigit()]
                                if len(coords) >= 2:
                                    self.head_pos = (coords[0], coords[1])
                            except: pass
                        elif k == 'mid.pos':
                            try:
                                coords = [int(float(c.strip())) for c in v.split(',') if c.strip().lstrip('-').isdigit()]
                                if len(coords) >= 2:
                                    self.mid_pos = (coords[0], coords[1])
                            except: pass

                    elif current_state is not None:
                        if k == 'type':
                            current_state_type = v.lower()
                        elif k == 'anim':
                            if v.lstrip('-').isdigit():
                                anim_id = int(v)
                                if current_state_type in ('explod', 'helper'):
                                    if current_state not in self.state_explods:
                                        self.state_explods[current_state] = []
                                    if anim_id not in self.state_explods[current_state]:
                                        self.state_explods[current_state].append(anim_id)
                                else:
                                    if anim_id not in self.state_anims[current_state]:
                                        self.state_anims[current_state].append(anim_id)
                        elif k == 'value' and current_state_type == 'changeanim':
                            if v.lstrip('-').isdigit():
                                anim_id = int(v)
                                if anim_id not in self.state_anims[current_state]:
                                    self.state_anims[current_state].append(anim_id)

def is_rle_garbage(pal_bytes):
    """
    Detect if a 768-byte candidate buffer is actually compressed PCX RLE image data
    rather than a real 256-color palette.
    """
    if not pal_bytes or len(pal_bytes) < 768:
        return True

    # Check if this is a real palette with unused entries filled with standard padding:
    # Magenta (255,0,255), White (255,255,255), Black (0,0,0), Cyan (0,255,255), Yellow (255,255,0)
    triplets = [pal_bytes[i:i+3] for i in range(0, 768, 3)]
    magenta_count = sum(1 for t in triplets if t == b'\xff\x00\xff')
    white_count = sum(1 for t in triplets if t == b'\xff\xff\xff')
    black_count = sum(1 for t in triplets if t == b'\x00\x00\x00')
    cyan_count = sum(1 for t in triplets if t == b'\x00\xff\xff')
    yellow_count = sum(1 for t in triplets if t == b'\xff\xff\x00')

    # If more than 30 entries are identical clean fill triplets, this is structured palette padding, NOT RLE data!
    if magenta_count > 30 or white_count > 30 or black_count > 50 or cyan_count > 30 or yellow_count > 30:
        return False

    c_high = sum(1 for b in pal_bytes[:768] if b >= 192)
    c_low = sum(1 for b in pal_bytes[:768] if b <= 15)

    # True RLE data consists of alternating non-uniform high and low bytes
    if (c_high / 768.0) > 0.40 and (c_low / 768.0) > 0.30:
        return True
    return False

def decode_mugen_act(raw_bytes):
    """
    Decode a MUGEN .act palette file following the official Elecbyte / Ikemen-GO specification:
    Up to 256 RGB triplets (first 768 bytes) are mapped in reverse index order:
    entry i in the .act file corresponds to sprite palette index (255 - i).
    """
    if not raw_bytes or len(raw_bytes) < 48:
        return None
    data = raw_bytes[:768]
    count = len(data) // 3
    pal = bytearray(768)
    for i in range(count):
        dst = (255 - i) * 3
        src = i * 3
        pal[dst:dst + 3] = data[src:src + 3]
    return bytes(pal)


class SFFv1Parser:
    def __init__(self, filepath):
        self.filepath = filepath
        self.images = {}
        self.initial_palette = None  # palette from sprite #0 (shared SFFv1 base location)
        self.first_palette = None
        self.stand_palette = None    # effective palette of stance sprite (0,0) following same_pal
        self.candidate_palettes = [] # list of (source_name, 768_bytes)
        self.parse()

    def parse(self):
        seen_pals = set()
        sprite_list = []
        with open(self.filepath, 'rb') as f:
            header = f.read(512)
            if not header.startswith(b'ElecbyteSpr'): return
            # Ensure SFFv1 header layout (SFFv2 has version[3] == 2 at offset 15)
            if len(header) >= 16 and header[15] not in (0, 1): return
            
            num_images = struct.unpack('<I', header[20:24])[0]
            first_offset = struct.unpack('<I', header[24:28])[0]
            
            next_offset = first_offset
            for idx in range(num_images):
                if next_offset == 0: break
                f.seek(next_offset)
                subheader = f.read(32)
                if len(subheader) < 32: break
                
                next_offset, data_length, x, y, grp, img, prev, same_pal = struct.unpack('<IIhhHHHxB', subheader[:20])
                
                pcx_data = b''
                own_pal = None
                if data_length > 0:
                    pcx_data = f.read(data_length)
                    # A PCX 256-color palette has the 0x0C (12) marker at offset -769 (or sprite #0 legacy tail)
                    if len(pcx_data) > 769 and pcx_data[-769] == 12:
                        cand_pal = pcx_data[-768:]
                        if not is_rle_garbage(cand_pal):
                            own_pal = cand_pal
                    elif idx == 0 and len(pcx_data) >= 768:
                        cand_pal = pcx_data[-768:]
                        if not is_rle_garbage(cand_pal):
                            own_pal = cand_pal

                    if idx == 0 and own_pal is not None:
                        self.initial_palette = own_pal

                    if own_pal is not None and (idx == 0 or same_pal == 0):
                        if not self.first_palette and grp < 9000:
                            self.first_palette = own_pal
                        if (grp == 0 or (grp == 9000 and img in (0, 1)) or not self.candidate_palettes) and own_pal not in seen_pals:
                            seen_pals.add(own_pal)
                            self.candidate_palettes.append((f"SFF({grp},{img})", own_pal))
                elif 0 <= prev < len(sprite_list):
                    # Linked SFFv1 sprite reuses the pixel buffer of sprite_list[prev]
                    pcx_data = sprite_list[prev]

                sprite_list.append(pcx_data)

                # Resolve effective stance (grp 0) palette following Elecbyte / Ikemen-GO sffv1PalState:
                # If (0,0) has same_pal != 0 (shared), it inherits sprite #0's initial_palette!
                if grp == 0 and self.stand_palette is None:
                    if same_pal == 0 and own_pal is not None:
                        self.stand_palette = own_pal
                    elif self.initial_palette is not None:
                        self.stand_palette = self.initial_palette
                    elif own_pal is not None:
                        self.stand_palette = own_pal

                if pcx_data and (grp, img) not in self.images:
                    self.images[(grp, img)] = {
                        'x': x,
                        'y': y,
                        'data': pcx_data
                    }

class AirParser:
    def __init__(self, filepath):
        self.filepath = filepath
        self.animations = {}
        self.parse()

    def parse(self):
        with open(self.filepath, 'r', errors='ignore') as f:
            lines = f.readlines()
            
        current_action = None
        for line in lines:
            line = line.split(';')[0].strip()
            if not line: continue
            
            if line.lower().startswith('[begin action'):
                try:
                    action_id = int(line.split()[2].replace(']', ''))
                    current_action = action_id
                    self.animations[current_action] = []
                except: pass
            elif current_action is not None and ',' in line:
                parts = [p.strip() for p in line.split(',')]
                if len(parts) >= 5:
                    try:
                        grp = int(parts[0])
                        img = int(parts[1])
                        air_ox = int(parts[2]) if parts[2] else 0
                        air_oy = int(parts[3]) if parts[3] else 0
                        delay = int(parts[4])
                        if delay == -1: delay = 10
                        
                        flip = parts[5].upper() if len(parts) > 5 and parts[5] else ""
                        blend = parts[6].upper() if len(parts) > 6 and parts[6] else ""
                        
                        if delay > 0:
                            self.animations[current_action].append({
                                'grp': grp,
                                'img': img,
                                'ox': air_ox,
                                'oy': air_oy,
                                'delay': delay,
                                'flip': flip,
                                'blend': blend
                            })
                    except: pass

def score_palette(pal_bytes, indices, trans_idx=0):
    """
    Score how well a 768-byte palette renders a character's body sprites given pixel indices.
    Detects index collapse (multiple distinct sprite indices mapping to zero/fill triplets),
    chroma-key masks, and single-hue monochromatic ramps across ALL hues (red, yellow, green,
    cyan, blue, magenta).
    Returns a float quality score in [0..55] for valid palettes, or -9999.0 if rejected.
    """
    if not pal_bytes or len(pal_bytes) < 768:
        return -9999.0
    
    if not indices or isinstance(indices[0], (tuple, list)):
        return 50.0
        
    if is_rle_garbage(pal_bytes):
        return -9999.0
    
    trans_set = {0}
    if trans_idx is not None:
        trans_set.add(trans_idx)
        
    used_indices = [idx for idx in indices if isinstance(idx, int) and idx not in trans_set]
    if not used_indices:
        return -9999.0
        
    unique_indices = set(used_indices)
    idx_to_rgb = {}
    for idx in unique_indices:
        if idx * 3 + 2 < len(pal_bytes):
            idx_to_rgb[idx] = (pal_bytes[idx * 3], pal_bytes[idx * 3 + 1], pal_bytes[idx * 3 + 2])

    if not idx_to_rgb:
        return -9999.0

    colors = set(idx_to_rgb.values())
    u_colors = len(colors)
    n_unique_idx = len(idx_to_rgb)

    # 1. Hard rejection for solid monochrome or severe index collapse
    # (e.g. 15 distinct sprite indices collapsing onto <= 4 fill colors)
    if u_colors <= 2 and n_unique_idx > 2:
        return -9999.0
    if n_unique_idx >= 6 and (u_colors / n_unique_idx) < 0.35:
        return -9999.0

    # Check how many distinct indices collapse onto pure (0,0,0) or onto a single identical fill triplet
    zero_idx_count = sum(1 for rgb in idx_to_rgb.values() if rgb == (0, 0, 0))
    rgb_idx_counts = {}
    for rgb in idx_to_rgb.values():
        rgb_idx_counts[rgb] = rgb_idx_counts.get(rgb, 0) + 1

    total = len(used_indices)
    total_lum = 0.0
    total_lum_sq = 0.0
    chroma_mask_count = 0
    black_count = 0
    neutral_pixel_count = 0
    skin_pixel_count = 0
    dark_anchor_count = 0
    bright_anchor_count = 0
    hue_bins = [0] * 12  # 12 x 30-degree HSV hue sectors
    chromatic_sat_sum = 0.0
    chromatic_count = 0
    color_pixel_counts = {}

    for idx in used_indices:
        rgb = idx_to_rgb.get(idx)
        if rgb is None:
            continue
        r, g, b = rgb
        color_pixel_counts[rgb] = color_pixel_counts.get(rgb, 0) + 1
        lum = 0.299 * r + 0.587 * g + 0.114 * b
        total_lum += lum
        total_lum_sq += lum * lum

        if r == 0 and g == 0 and b == 0:
            black_count += 1
        if lum < 65.0:
            dark_anchor_count += 1
        elif lum > 145.0:
            bright_anchor_count += 1

        # Pure MUGEN chroma-key background masks: pure magenta, pure green, pure cyan
        # (Note: bright yellow (255,255,0) is legitimate for hair/visors/armor and is NOT a chroma mask)
        if (r >= 220 and g <= 15 and b >= 220) or \
           (r <= 15 and g >= 220 and b <= 15) or \
           (r <= 15 and g >= 240 and b >= 240):
            chroma_mask_count += 1

        # Classify neutral (achromatic outlines/whites/greys/blacks) vs chromatic pixels
        if (r < 28 and g < 28 and b < 28) or (r > 232 and g > 232 and b > 232) or \
           (abs(r - g) < 16 and abs(g - b) < 16 and abs(r - b) < 16):
            neutral_pixel_count += 1
        else:
            h, s, v = colorsys.rgb_to_hsv(r / 255.0, g / 255.0, b / 255.0)
            if s > 0.20 and v > 0.16:
                b_idx = int(h * 12.0) % 12
                hue_bins[b_idx] += 1
                chromatic_count += 1
                chromatic_sat_sum += s
                hue_deg = h * 360.0
                if 10.0 <= hue_deg <= 42.0 and r > g >= b and 0.20 <= s <= 0.78 and v >= 0.35:
                    skin_pixel_count += 1

    chroma_mask_ratio = chroma_mask_count / total
    black_ratio = black_count / total
    neutral_ratio = neutral_pixel_count / total
    chrom_ratio = chromatic_count / total

    # 2. Reject palettes with chroma-key background leaks (> 3% pure magenta/green/cyan)
    if chroma_mask_ratio > 0.03:
        return -9999.0

    # 3. Reject unpopulated zero-padding collapse while preserving intentional dark outfits
    # (Intentional black outfits map 1-2 black indices; broken palettes collapse >= 4 indices onto (0,0,0))
    if (zero_idx_count >= 4 and black_ratio > 0.32) or (black_ratio > 0.82 and n_unique_idx >= 5):
        return -9999.0

    # Reject non-zero fill padding collapse (>= 4 distinct indices mapping to the exact same color on > 40% of body)
    for rgb, idx_cnt in rgb_idx_counts.items():
        if idx_cnt >= 4 and (color_pixel_counts.get(rgb, 0) / total) > 0.40:
            return -9999.0

    # 4. All-hue monochromatic ramp detection (catches 15-shade yellow/red/cyan/blue FX gradients
    #    without penalizing legitimate warm Red/Orange + natural Skin 1P outfits)
    mono_penalty = 0.0
    distinct_hue_families = 0
    if chromatic_count > 0:
        max_2bin = max(hue_bins[i] + hue_bins[(i + 1) % 12] for i in range(12))
        max_band_ratio = max_2bin / chromatic_count
        avg_sat = chromatic_sat_sum / chromatic_count
        distinct_hue_families = sum(1 for c in hue_bins if (c / chromatic_count) >= 0.06)

        if max_band_ratio > 0.94 and n_unique_idx >= 5:
            # Pure hyper-saturated neon ramp (avg_sat > 0.92 with almost no neutral outlines)
            if avg_sat > 0.92 and neutral_ratio < 0.08:
                return -9999.0
            # Washed-out monochrome ramp with zero warm skin tones (e.g. all-blue, all-green, all-cyan, blown-out yellow)
            if skin_pixel_count == 0 and neutral_ratio < 0.18:
                if max_band_ratio > 0.98 and neutral_ratio < 0.06:
                    return -9999.0
                mono_penalty = 35.0
        elif max_band_ratio > 0.88 and neutral_ratio < 0.18 and distinct_hue_families <= 1 and skin_pixel_count == 0:
            mono_penalty = 25.0

    avg_lum = total_lum / total
    lum_var = max(0.0, (total_lum_sq / total) - (avg_lum * avg_lum))
    lum_std = lum_var ** 0.5

    # 5. Composite perceptual quality score bounded in [0..32]
    coverage = min(1.0, u_colors / max(n_unique_idx, 1))
    score = coverage * 18.0

    # Multi-hue richness & natural skin anchoring
    score += min(3, distinct_hue_families) * 2.5
    if skin_pixel_count > 0 and (0.04 <= (skin_pixel_count / total) <= 0.75):
        score += 3.5

    # Contrast & exposure bonus for crisp LED matrix rendering
    if 20.0 <= avg_lum <= 210.0:
        score += 4.0
    elif avg_lum < 12.0 or avg_lum > 225.0:
        score -= 20.0

    if lum_std >= 32.0 and dark_anchor_count > 0 and bright_anchor_count > 0:
        score += 3.0

    return score - mono_penalty


def _palettes_match_on_indices(pal_a, pal_b, unique_indices):
    if not pal_a or not pal_b or len(pal_a) < 768 or len(pal_b) < 768 or not unique_indices:
        return False
    matches = 0
    checked = 0
    for idx in unique_indices:
        if idx > 0 and idx * 3 + 2 < 768:
            checked += 1
            if pal_a[idx * 3 : idx * 3 + 3] == pal_b[idx * 3 : idx * 3 + 3]:
                matches += 1
    return checked > 0 and (matches / checked) >= 0.90


def resolve_master_palette(char_dir, sff, def_parser=None):
    """
    Resolve the authentic 1P master palette for a MUGEN character:
      - Decodes external .act files using Elecbyte / Ikemen-GO reverse index order (dest = 255 - i)
      - Honors explicit canonical 1P filenames (Normal/Default/Classic/Original), pal.defaults,
        Capcom 6-button LP (pal4 = *01.act) conventions, and SFFv1 shared stance palette consensus
      - Validates candidates across multiple body frames (stance + walk + attack)
    """
    char_name = os.path.basename(char_dir)
    
    # Sample pixel indices across stance (0,0) + walk/attack body sprites for robust multi-pose validation
    candidate_keys = []
    if (0, 0) in sff.images:
        candidate_keys.append((0, 0))
    for k in sorted(sff.images.keys()):
        if k[0] in (0, 1, 5, 10, 20, 21, 40, 100, 200, 5000) and k not in candidate_keys:
            candidate_keys.append(k)
    for k in sorted(sff.images.keys()):
        if k[0] < 9000 and k not in candidate_keys:
            candidate_keys.append(k)
            
    best_indices = []
    sampled_poses = 0
    anchor_band = None
    
    for k in candidate_keys:
        info = sff.images[k]
        try:
            im = Image.open(io.BytesIO(info['data']))
            im.load()
            ind = list(im.get_flattened_data()) if hasattr(im, 'get_flattened_data') else list(im.getdata())
            if ind and isinstance(ind[0], (tuple, list)):
                return sff.stand_palette or sff.first_palette or (b'\x00' * 768)
            non_zero = [x for x in ind if isinstance(x, int) and x != 0]
            u_set = set(non_zero)
            if len(u_set) >= 6:
                if anchor_band is None:
                    anchor_band = u_set
                    best_indices.extend(ind)
                    sampled_poses += 1
                elif len(u_set & anchor_band) >= max(2, int(len(anchor_band) * 0.4)) and k[0] in (20, 21, 200, 210):
                    best_indices.extend(ind)
                    sampled_poses += 1
                if sampled_poses >= 3:
                    break
            elif not best_indices and u_set:
                best_indices = list(ind)
        except:
            pass
            
    if not best_indices:
        return sff.stand_palette or sff.first_palette or (b'\x00' * 768)

    unique_used = {x for x in best_indices if isinstance(x, int) and x != 0}
    candidates = []
    seen = set()
    
    def add_cand(name, p_bytes, bonus):
        if not p_bytes or len(p_bytes) < 768:
            return
        p_slice = bytes(p_bytes[:768])
        if p_slice not in seen:
            seen.add(p_slice)
            candidates.append((name, p_slice, bonus))

    def read_act_pair(path):
        try:
            with open(path, 'rb') as f:
                raw = f.read(1024)
            rev = decode_mugen_act(raw)
            fwd = raw[:768] if len(raw) >= 768 else None
            return rev, fwd
        except:
            return None, None

    canonical_1p_stems = ('normal', 'default', 'classic', 'original')
    fallback_fwd_cands = []

    if def_parser and (def_parser.palettes or getattr(def_parser, 'all_def_palettes', None)):
        by_slot = def_parser.palettes
        all_entries = getattr(def_parser, 'all_def_palettes', None) or list(sorted(by_slot.items()))

        # 1. Explicit canonical 1P filename in DEF (e.g. Normal.act, Default.act, Classic.act, Original.act, CammyDefault.act) (+220)
        for slot, p in all_entries:
            stem = os.path.splitext(os.path.basename(p))[0].lower()
            if stem in canonical_1p_stems or any(stem.endswith(kw) for kw in canonical_1p_stems):
                rev, fwd = read_act_pair(p)
                add_cand(f"DEF(1P:{os.path.basename(p)})", rev, 220.0)
                if fwd:
                    fallback_fwd_cands.append((f"DEF_FWD(1P:{os.path.basename(p)})", fwd, 30.0))

        # 2. SFF(stand) == DEF(pal1) 2-of-2 consensus when pal.defaults was customized to a high slot (+215)
        if 1 in by_slot and sff.stand_palette:
            rev1, _ = read_act_pair(by_slot[1])
            pd0 = def_parser.pal_defaults[0] if def_parser.pal_defaults else None
            if rev1 and pd0 not in (None, 1, 4) and _palettes_match_on_indices(rev1, sff.stand_palette, unique_used):
                add_cand(f"DEF(pal1==SFF:{os.path.basename(by_slot[1])})", rev1, 215.0)

        # 3. Capcom 6-button LP=pal4 convention when pal.defaults is omitted or left at [1,2,3...]
        #    while pal1 is *04.act / *4.act (LK alt) and pal4 is *01.act / <char>.act (LP 1P) (+210)
        if 4 in by_slot:
            n4 = os.path.splitext(os.path.basename(by_slot[4]))[0].lower()
            n1 = os.path.splitext(os.path.basename(by_slot[1]))[0].lower() if 1 in by_slot else ""
            pd0 = def_parser.pal_defaults[0] if def_parser.pal_defaults else None
            if (pd0 is None and n4.endswith('01')) or \
               (pd0 == 1 and (n1.endswith('04') or n1.endswith('4')) and (n4.endswith('01') or not any(c.isdigit() for c in n4))):
                rev4, fwd4 = read_act_pair(by_slot[4])
                add_cand(f"DEF(pal4_1P:{os.path.basename(by_slot[4])})", rev4, 210.0)
                if fwd4:
                    fallback_fwd_cands.append((f"DEF_FWD(pal4:{os.path.basename(by_slot[4])})", fwd4, 28.0))

        # 4. Author's pal.defaults order (primary 1P slot +200; secondary defaults +150 so alts never override valid 1P)
        for idx_d, slot in enumerate(def_parser.pal_defaults):
            if slot in by_slot:
                rev, fwd = read_act_pair(by_slot[slot])
                bonus = 200.0 if idx_d == 0 else 150.0
                add_cand(f"DEF(pal{slot}:default:{os.path.basename(by_slot[slot])})", rev, bonus)
                if fwd:
                    fallback_fwd_cands.append((f"DEF_FWD(pal{slot}:default)", fwd, 25.0))

        # 5. Remaining non-default DEF alt slots (+120..+130 — only win if 1P default & SFF are invalid)
        for slot, p in all_entries:
            rev, fwd = read_act_pair(p)
            slot_bonus = 130.0 if slot in (1, 4) else 120.0
            add_cand(f"DEF(pal{slot}:{os.path.basename(p)})", rev, slot_bonus)
            if fwd:
                fallback_fwd_cands.append((f"DEF_FWD(pal{slot})", fwd, 20.0))

    # 6. SFF Canonical Stand Palette (group 0 or inherited sprite #0 shared palette) (+196)
    if sff.stand_palette:
        add_cand("SFF(stand)", sff.stand_palette, 196.0)
                    
    # 7. SFF First Body Palette (+95) & Candidate SFF Palettes (+65..+80)
    if sff.first_palette:
        add_cand("SFF(first)", sff.first_palette, 95.0)
    for cname, pdata in sff.candidate_palettes:
        add_cand(cname, pdata, 80.0 if "9000,1" in cname else 65.0)
            
    # 8. Additional .act files in character folder (+70 reversed, +15 forward fallback)
    for af in sorted(glob.glob(os.path.join(char_dir, "*.act")) + glob.glob(os.path.join(char_dir, "*.ACT"))):
        rev, fwd = read_act_pair(af)
        add_cand(f"ACT({os.path.basename(af)})", rev, 70.0)
        if fwd:
            fallback_fwd_cands.append((f"ACT_FWD({os.path.basename(af)})", fwd, 15.0))

    # 9. Non-standard forward-ordered .act fallbacks (only win if all canonical MUGEN palettes fail)
    for fname, fpal, fbonus in fallback_fwd_cands:
        add_cand(fname, fpal, fbonus)
            
    if not candidates:
        return sff.stand_palette or sff.first_palette or (b'\x00' * 768)
        
    best_cand = None
    best_score = -999999.0
    best_name = ""
    for name, pal, bonus in candidates:
        sc = score_palette(pal, best_indices, trans_idx=0)
        if sc > -5000.0:
            total_score = sc + bonus
            if total_score > best_score:
                best_score = total_score
                best_cand = pal
                best_name = name
                
    if best_cand:
        logging.info(f"{char_name}: palette={best_name} (score={best_score:.1f})")
        return best_cand
        
    return sff.stand_palette or sff.first_palette or (b'\x00' * 768)


def process_character(char_dir, out_dir, target_height=None, extract_mode=None, custom_scale=None, compress_fgt=None):
    if target_height is None:
        target_height = globals().get('TARGET_HEIGHT', 32)
    if extract_mode is None:
        extract_mode = globals().get('EXTRACT_MODE', 'FULLSIZE')
    if custom_scale is None:
        custom_scale = globals().get('CUSTOM_SCALE', None)
    if compress_fgt is None:
        compress_fgt = globals().get('COMPRESS_FGT', False)

    char_name = os.path.basename(char_dir)
    def_parser = DefParser(char_dir)

    # 1. Official SFF Sprite File
    sff_path = def_parser.sff_file
    if not sff_path or not os.path.isfile(sff_path):
        sff_files = glob.glob(os.path.join(char_dir, "*.sff")) + glob.glob(os.path.join(char_dir, "*.SFF"))
        if not sff_files: return False
        sff_path = sff_files[0]

    # 2. Official AIR Animation File
    air_path = def_parser.air_file
    if not air_path or not os.path.isfile(air_path):
        air_files = glob.glob(os.path.join(char_dir, "*.air")) + glob.glob(os.path.join(char_dir, "*.AIR"))
        if not air_files: return False
        air_path = air_files[0]

    # 3. Official CNS / ST State Files
    cns_paths = def_parser.cns_files
    if not cns_paths:
        cns_paths = glob.glob(os.path.join(char_dir, "*.cns")) + glob.glob(os.path.join(char_dir, "*.st"))
    cns = CnsParser(cns_paths)

    sff = SFFv1Parser(sff_path)
    air = AirParser(air_path)

    master_palette = resolve_master_palette(char_dir, sff, def_parser)
    if not master_palette:
        return False

    required_anims = {}
    
    # 1. Stand (Primary: CNS State 0 -> Heuristic: 0, 5, 10, 11, 20 -> First available)
    stand_anim_id = None
    for a_id in cns.state_anims.get(0, []):
        if a_id in air.animations and len(air.animations[a_id]) > 0:
            stand_anim_id = a_id
            break
    if stand_anim_id is None:
        for act_id in [0, 5, 10, 11, 20]:
            if act_id in air.animations and len(air.animations[act_id]) > 0:
                stand_anim_id = act_id
                break
    if stand_anim_id is None and air.animations:
        stand_anim_id = list(air.animations.keys())[0]
    if stand_anim_id is not None:
        required_anims[stand_anim_id] = 'stand'
    
    # 2. Walk (Primary: CNS State 20/21 -> Heuristic: 20, 21, 100, 105, 106, 110, 115, 120, 40)
    walk_anim_id = None
    for st_id in [20, 21]:
        for a_id in cns.state_anims.get(st_id, []):
            if a_id in air.animations and a_id not in required_anims and len(air.animations[a_id]) > 0:
                walk_anim_id = a_id
                break
        if walk_anim_id is not None: break
    if walk_anim_id is None:
        for act_id in [20, 21, 100, 105, 106, 110, 115, 120, 40]:
            if act_id in air.animations and act_id not in required_anims and len(air.animations[act_id]) > 0:
                walk_anim_id = act_id
                break
    if walk_anim_id is not None:
        required_anims[walk_anim_id] = 'walk'

    # 3. Attack (Primary: CNS States 200..999 -> Heuristic: range 200..999)
    attack_anim_id = None
    for st_id in range(200, 1000):
        for a_id in cns.state_anims.get(st_id, []):
            if a_id in air.animations and a_id not in required_anims and len(air.animations[a_id]) > 0:
                attack_anim_id = a_id
                break
        if attack_anim_id is not None: break
    if attack_anim_id is None:
        for act_id in range(200, 1000):
            if act_id in air.animations and act_id not in required_anims and len(air.animations[act_id]) > 0:
                attack_anim_id = act_id
                break
    if attack_anim_id is not None:
        required_anims[attack_anim_id] = 'attack'
            
    # 4. Hit (Primary: CNS States 5000, 5001, 5002, 5010, 5020 -> Heuristic: range 5000..5299)
    hit_anim_id = None
    for st_id in [5000, 5001, 5002, 5010, 5020]:
        for a_id in cns.state_anims.get(st_id, []):
            if a_id in air.animations and a_id not in required_anims and len(air.animations[a_id]) > 0:
                hit_anim_id = a_id
                break
        if hit_anim_id is not None: break
    if hit_anim_id is None:
        for act_id in range(5000, 5300):
            if act_id in air.animations and act_id not in required_anims and len(air.animations[act_id]) > 0:
                hit_anim_id = act_id
                break
    if hit_anim_id is not None:
        required_anims[hit_anim_id] = 'hit'
            
    # 5. Fall (Primary: CNS States 5030, 5050, 5070, 5080, 5100, 5110 -> Heuristic: 5030..5150)
    fall_anim_id = None
    for st_id in [5030, 5050, 5070, 5080, 5100, 5110, 5120, 5150]:
        for a_id in cns.state_anims.get(st_id, []):
            if a_id in air.animations and a_id not in required_anims and len(air.animations[a_id]) > 0:
                fall_anim_id = a_id
                break
        if fall_anim_id is not None: break
    if fall_anim_id is None:
        for act_id in [5030, 5050, 5070, 5080, 5100, 5110, 5120, 5150]:
            if act_id in air.animations and act_id not in required_anims and len(air.animations[act_id]) > 0:
                fall_anim_id = act_id
                break
    if fall_anim_id is not None:
        required_anims[fall_anim_id] = 'fall'

    # 6. Win (Primary: CNS States 180..189, 190..199, 170..179 -> Heuristic: 180..199, 170..179)
    win_anim_id = None
    for st_id in list(range(180, 200)) + list(range(170, 180)):
        for a_id in cns.state_anims.get(st_id, []):
            if a_id in air.animations and a_id not in required_anims and len(air.animations[a_id]) > 0:
                win_anim_id = a_id
                break
        if win_anim_id is not None: break
    if win_anim_id is None:
        for act_id in list(range(180, 200)) + list(range(170, 180)):
            if act_id in air.animations and act_id not in required_anims and len(air.animations[act_id]) > 0:
                win_anim_id = act_id
                break
    if win_anim_id is not None:
        required_anims[win_anim_id] = 'win'

    # Collect reference body pixel indices and stance dimensions from stand/walk so special/super
    # selection and Pass 1 skip disembodied MUGEN Helpers, projectiles, and 320x240/640x480 fullscreen cut-ins
    body_ref_indices = set()
    ref_stand_w, ref_stand_h = 0, 0
    for base_aid in [a for a, n in required_anims.items() if n in ('stand', 'walk')]:
        for fr in air.animations.get(base_aid, [])[:8]:
            if (fr['grp'], fr['img']) in sff.images:
                try:
                    im_b = Image.open(io.BytesIO(sff.images[(fr['grp'], fr['img'])]['data']))
                    ref_stand_w = max(ref_stand_w, im_b.width)
                    ref_stand_h = max(ref_stand_h, im_b.height)
                    ind_b = list(im_b.get_flattened_data()) if hasattr(im_b, 'get_flattened_data') else list(im_b.getdata())
                    body_ref_indices.update(x for x in ind_b if isinstance(x, int) and x != 0)
                except:
                    pass

    max_allowed_frame_w = max(280, int(ref_stand_w * 3.0)) if ref_stand_w > 0 else 400
    max_allowed_frame_h = max(240, int(ref_stand_h * 2.6)) if ref_stand_h > 0 else 320

    def is_body_animation(act_id):
        frs = air.animations.get(act_id)
        if not frs:
            return False
        sff_frs = [fr for fr in frs if (fr['grp'], fr['img']) in sff.images]
        if not sff_frs:
            return False
        # Reject pure additive/subtractive FX animations (100% blend='A'/'S' beams, sparks, slashes)
        non_blend_frs = [fr for fr in sff_frs if not fr.get('blend', '').startswith(('A', 'S'))]
        if not non_blend_frs:
            return False
        anim_indices = set()
        max_w, max_h = 0, 0
        kept_body_frames = 0
        has_truecolor = False
        nz_pixels = 0
        black_pixels = 0
        black_collapse_indices = set()
        for fr in non_blend_frs[:12]:
            try:
                im_c = Image.open(io.BytesIO(sff.images[(fr['grp'], fr['img'])]['data']))
                if im_c.width > max_allowed_frame_w or im_c.height > max_allowed_frame_h:
                    continue
                kept_body_frames += 1
                max_w = max(max_w, im_c.width)
                max_h = max(max_h, im_c.height)
                ind_c = list(im_c.get_flattened_data()) if hasattr(im_c, 'get_flattened_data') else list(im_c.getdata())
                if ind_c and isinstance(ind_c[0], (tuple, list)):
                    has_truecolor = True
                else:
                    for x in ind_c:
                        if isinstance(x, int) and x != 0:
                            anim_indices.add(x)
                            nz_pixels += 1
                            if x * 3 + 2 < len(master_palette) and (
                                master_palette[x * 3],
                                master_palette[x * 3 + 1],
                                master_palette[x * 3 + 2],
                            ) == (0, 0, 0):
                                black_pixels += 1
                                black_collapse_indices.add(x)
            except:
                pass
        # Reject invisible 1x1 / tiny helper dummy sprites or purely fullscreen cut-in actions
        if kept_body_frames == 0 or max_w < 8 or max_h < 12:
            return False
        if not has_truecolor:
            # Reject separate-palette Helper animations whose indices collapse onto unallocated (0,0,0) slots
            if nz_pixels > 0 and len(black_collapse_indices) >= 4 and (black_pixels / nz_pixels) > 0.60:
                return False
            if body_ref_indices:
                overlap = len(anim_indices & body_ref_indices)
                if overlap < min(2, len(body_ref_indices)) or (overlap / max(1, len(body_ref_indices))) < 0.20:
                    return False
        return True

    # 7. Specials (Primary: CNS States 1000..2999 -> Heuristic: 1000..2999)
    special_count = 0
    for st_id in range(1000, 3000):
        for a_id in cns.state_anims.get(st_id, []):
            if a_id in air.animations and a_id not in required_anims and is_body_animation(a_id):
                special_count += 1
                required_anims[a_id] = f'special{special_count}'
                if special_count >= 3: break
        if special_count >= 3: break
    if special_count < 3:
        for act_id in range(1000, 3000):
            if act_id in air.animations and act_id not in required_anims and is_body_animation(act_id):
                special_count += 1
                required_anims[act_id] = f'special{special_count}'
                if special_count >= 3: break

    # 8. Supers (Primary: CNS States 3000..4999 -> Heuristic: 3000..4999)
    super_count = 0
    for st_id in range(3000, 5000):
        for a_id in cns.state_anims.get(st_id, []):
            if a_id in air.animations and a_id not in required_anims and is_body_animation(a_id):
                super_count += 1
                required_anims[a_id] = f'super{super_count}'
                if super_count >= 3: break
        if super_count >= 3: break
    if super_count < 3:
        for act_id in range(3000, 5000):
            if act_id in air.animations and act_id not in required_anims and is_body_animation(act_id):
                super_count += 1
                required_anims[act_id] = f'super{super_count}'
                if super_count >= 3: break

    # Pass 1: Collect valid frames, calculate global bounding box and base scale
    all_valid_frames = {}
    global_min_x, global_min_y, global_max_x, global_max_y = 9999, 9999, -9999, -9999
    walk_h = None
    stand_head_y_local = 0
    
    for anim_id, anim_name in required_anims.items():
        if anim_id not in air.animations: continue
        frames = air.animations[anim_id]
        if not frames: continue

        valid_frames = []
        for f in frames:
            if (f['grp'], f['img']) in sff.images:
                img_info = sff.images[(f['grp'], f['img'])]
                try:
                    img_obj = Image.open(io.BytesIO(img_info['data']))

                    # Skip 320x240 / 640x480 fullscreen super cut-in / stage blackout background sprites
                    if anim_name not in ('stand', 'walk') and (
                        img_obj.width > max_allowed_frame_w or img_obj.height > max_allowed_frame_h
                    ):
                        continue
                    
                    # Apply flip if specified in .air
                    flip = f.get('flip', '')
                    if 'H' in flip and 'V' in flip:
                        img_obj = img_obj.transpose(Image.Transpose.ROTATE_180)
                    elif 'H' in flip:
                        img_obj = img_obj.transpose(Image.Transpose.FLIP_LEFT_RIGHT)
                    elif 'V' in flip:
                        img_obj = img_obj.transpose(Image.Transpose.FLIP_TOP_BOTTOM)

                    raw_ind = list(img_obj.get_flattened_data()) if hasattr(img_obj, 'get_flattened_data') else list(img_obj.getdata())
                    if not raw_ind:
                        continue
                    if isinstance(raw_ind[0], (tuple, list)):
                        colors = img_obj.convert('RGB').getcolors(256)
                        if colors is not None and len(colors) <= 2:
                            continue
                    else:
                        frame_nz = {int(v) for v in raw_ind if int(v) != 0}
                        if not frame_nz:
                            continue
                        # Skip disembodied additive/subtractive FX flash frames inserted mid-animation
                        if f.get('blend', '').startswith(('A', 'S')) and body_ref_indices and not (frame_nz & body_ref_indices):
                            continue
                        mapped_cols = {
                            (master_palette[idx * 3], master_palette[idx * 3 + 1], master_palette[idx * 3 + 2])
                            for idx in frame_nz
                            if idx * 3 + 2 < len(master_palette)
                            and (master_palette[idx * 3], master_palette[idx * 3 + 1], master_palette[idx * 3 + 2])
                            not in ((0, 0, 0), (255, 0, 255), (0, 255, 255), (0, 255, 0))
                        }
                        if len(mapped_cols) < 2 and len(frame_nz) > 2:
                            continue
                        
                except Exception as e:
                    continue
                
                ox, oy = img_info['x'], img_info['y']
                
                min_x = -ox
                min_y = -oy
                max_x = img_obj.width - ox
                max_y = img_obj.height - oy
                
                # Skip crazy off-screen helper/projectile coordinates
                if anim_name not in ('stand', 'walk') and (
                    min_x < -max_allowed_frame_w or min_y < -max_allowed_frame_h
                    or max_x > max_allowed_frame_w or max_y > max_allowed_frame_h
                ):
                    continue
                if min_x < -1000 or min_y < -1000 or max_x > 1000 or max_y > 1000:
                    continue
                    
                global_min_x = min(global_min_x, min_x)
                global_min_y = min(global_min_y, min_y)
                global_max_x = max(global_max_x, max_x)
                global_max_y = max(global_max_y, max_y)
                
                valid_frames.append({
                    'img': img_obj,
                    'ox': ox,
                    'oy': oy,
                    'delay': f['delay'],
                    'min_y': min_y,
                    'max_y': max_y
                })

        if valid_frames:
            # Cap maximum frames per animation to 30 frames to avoid memory overload
            if len(valid_frames) > 30:
                valid_frames = valid_frames[:30]
            all_valid_frames[anim_name] = valid_frames
            if anim_name in ['stand', 'walk'] and walk_h is None:
                # Compute local max_y and min_y to determine the base scale
                l_min = min([fr['min_y'] for fr in valid_frames])
                l_max = max([fr['max_y'] for fr in valid_frames])
                walk_h = l_max - l_min
                stand_head_y_local = l_min

    if not all_valid_frames: return False
    
    # Universal Smart Fallbacks: allow characters missing specific animation states to use valid alternatives
    # 1. Fallback for 'stand' if missing
    if 'stand' not in all_valid_frames:
        for alt in ['walk', 'win', 'attack']:
            if alt in all_valid_frames:
                all_valid_frames['stand'] = all_valid_frames[alt]
                break
        if 'stand' not in all_valid_frames and all_valid_frames:
            all_valid_frames['stand'] = list(all_valid_frames.values())[0]

    if 'stand' not in all_valid_frames:
        logging.warning(f"Character {char_name} has no valid standing frames. Skipping.")
        return False

    # 2. Fallback for 'walk' -> use 'stand'
    if 'walk' not in all_valid_frames:
        all_valid_frames['walk'] = all_valid_frames['stand']

    # 3. Fallback for 'attack' -> use special1..3, super1..3, win, walk, or stand
    if 'attack' not in all_valid_frames:
        for alt in ['special1', 'super1', 'special2', 'super2', 'special3', 'super3', 'win', 'walk', 'stand']:
            if alt in all_valid_frames:
                all_valid_frames['attack'] = all_valid_frames[alt]
                break

    # 4. Fallback for 'hit' -> use 'fall' or last frame of 'stand'
    if 'hit' not in all_valid_frames:
        if 'fall' in all_valid_frames:
            all_valid_frames['hit'] = all_valid_frames['fall']
        elif 'stand' in all_valid_frames:
            all_valid_frames['hit'] = all_valid_frames['stand'][-1:]

    # 5. Fallback for 'fall' -> use 'hit'
    if 'fall' not in all_valid_frames and 'hit' in all_valid_frames:
        all_valid_frames['fall'] = all_valid_frames['hit']

    # 6. Fallback for 'win' -> use 'stand'
    if 'win' not in all_valid_frames:
        all_valid_frames['win'] = all_valid_frames.get('stand', all_valid_frames.get('walk'))

    # Ensure all mandatory animations are satisfied
    for req in ['stand', 'walk', 'attack', 'hit', 'win']:
        if req not in all_valid_frames:
            logging.warning(f"Character {char_name} missing mandatory animation '{req}'. Skipping.")
            return False

    if walk_h is None or walk_h <= 0: walk_h = global_max_y - global_min_y
    if walk_h <= 0: walk_h = target_height
    
    # Cap global bounds to prevent massive RAM usage
    global_min_x = max(-500, global_min_x)
    global_min_y = max(-500, global_min_y)
    global_max_x = min(500, global_max_x)
    global_max_y = min(500, global_max_y)
    
    orig_w = global_max_x - global_min_x
    orig_h = global_max_y - global_min_y
    
    if orig_w <= 0 or orig_h <= 0: return False

    if custom_scale is not None and float(custom_scale) > 0:
        scale = float(custom_scale)
    elif extract_mode == 'SCALED':
        scale = 1.0
        if walk_h > target_height:
            scale = target_height / walk_h
        canvas_w = max(1, int(orig_w * scale))
        canvas_h = max(1, int(orig_h * scale))
    else:
        # FULLSIZE Mode
        scale = 1.0
        if target_height == 32:
            scale = 0.5
            
    canvas_w = max(1, int(orig_w * scale))
    canvas_h = max(1, int(orig_h * scale))

    # Cap maximum canvas dimensions to prevent runaway RAM consumption on embedded systems & RPi
    MAX_CANVAS_W = 256
    MAX_CANVAS_H = 128
    if canvas_w > MAX_CANVAS_W or canvas_h > MAX_CANVAS_H:
        downscale = min(MAX_CANVAS_W / canvas_w, MAX_CANVAS_H / canvas_h)
        scale *= downscale
        canvas_w = max(1, int(orig_w * scale))
        canvas_h = max(1, int(orig_h * scale))
        
    ground_y = int(-global_min_y * scale)
    origin_x = int(-global_min_x * scale)
    head_y = int((-global_min_y + stand_head_y_local) * scale)

    # Pass 2: Render and save frames
    char_out_dir = os.path.join(out_dir, char_name)
    os.makedirs(char_out_dir, exist_ok=True)
    
    for anim_name, valid_frames in all_valid_frames.items():
        COMPRESS = compress_fgt
        ext = ".fgt.gz" if COMPRESS else ".fgt"
        out_file = os.path.join(char_out_dir, f"{anim_name}{ext}")
        
        import gzip
        open_func = gzip.open if COMPRESS else open
        with open_func(out_file, 'wb') as f:
            f.write(b'FGT')
            f.write(struct.pack('<B', 1))
            f.write(struct.pack('<H', canvas_w))
            f.write(struct.pack('<H', canvas_h))
            f.write(struct.pack('<H', len(valid_frames)))
            f.write(struct.pack('<H', TRANSPARENT_COLOR_565))
            
            for fr in valid_frames:
                delay = fr['delay']
                if delay < 0: delay = 65535
                elif delay > 65535: delay = 65535
                f.write(struct.pack('<H', delay))

            for fr in valid_frames:
                img_obj = fr['img']
                paste_x = -global_min_x - fr['ox']
                paste_y = -global_min_y - fr['oy']
                
                try:
                    if hasattr(img_obj, 'get_flattened_data'):
                        indices = list(img_obj.get_flattened_data())
                    else:
                        indices = list(img_obj.getdata())
                except:
                    indices = [0] * (img_obj.width * img_obj.height)
                
                rgba_canvas = Image.new('RGBA', (orig_w, orig_h), (0,0,0,0))
                rgba_pixels = rgba_canvas.load()
                
                for py in range(img_obj.height):
                    for px in range(img_obj.width):
                        cx = paste_x + px
                        cy = paste_y + py
                        if 0 <= cx < orig_w and 0 <= cy < orig_h:
                            val = indices[py * img_obj.width + px]
                            if isinstance(val, tuple):
                                if len(val) >= 4:
                                    if val[3] > 0:
                                        rgba_pixels[cx, cy] = val
                                elif val != (0, 255, 0) and val != (255, 0, 255) and val != (0, 255, 255):
                                    rgba_pixels[cx, cy] = (val[0], val[1], val[2], 255)
                            else:
                                idx = int(val)
                                if idx != 0 and idx * 3 + 2 < len(master_palette):
                                    r = master_palette[idx*3]
                                    g = master_palette[idx*3 + 1]
                                    b = master_palette[idx*3 + 2]
                                    # Filter out debug chroma key backgrounds if any
                                    if (r, g, b) not in [(255, 0, 255), (0, 255, 255), (0, 255, 0)]:
                                        rgba_pixels[cx, cy] = (r, g, b, 255)
                                        
                if orig_w != canvas_w or orig_h != canvas_h:
                    rgba_canvas = rgba_canvas.resize((canvas_w, canvas_h), Image.Resampling.NEAREST)
                
                cropped_data = rgba_canvas.get_flattened_data() if hasattr(rgba_canvas, 'get_flattened_data') else rgba_canvas.getdata()
                for r, g, b, a in cropped_data:
                    if a < 128:
                        f.write(struct.pack('<H', TRANSPARENT_COLOR_565))
                    else:
                        c565 = rgb888_to_rgb565(r, g, b)
                        if c565 == TRANSPARENT_COLOR_565: c565 = 0x0001
                        f.write(struct.pack('<H', c565))
                        
    stand_h = int(walk_h * scale) if walk_h else canvas_h
    return {
        'height': stand_h if stand_h > 0 else canvas_h,
        'canvas_height': canvas_h,
        'ground_y': ground_y,
        'head_y': head_y,
        'origin_x': origin_x,
        'width': canvas_w,
        'has_special': special_count > 0,
        'has_super': super_count > 0,
        'special_count': special_count,
        'super_count': super_count
    }

def process_character_task(args):
    """
    Top-level task runner for multiprocessing / multithreading.
    args: (char_dir, out_dir, target_height, extract_mode, custom_scale, compress_fgt)
    """
    char_dir, out_dir, target_height, extract_mode, custom_scale, compress_fgt = args
    char_name = os.path.basename(char_dir)
    try:
        res = process_character(
            char_dir,
            out_dir,
            target_height=target_height,
            extract_mode=extract_mode,
            custom_scale=custom_scale,
            compress_fgt=compress_fgt
        )
        return char_name, res
    except Exception as e:
        logging.error(f"Error processing {char_name}: {e}")
        return char_name, False

TARGET_HEIGHT = 32

if __name__ == "__main__":
    import argparse
    import concurrent.futures
    
    default_workers = max(1, (os.cpu_count() or 2) // 2)
    
    parser = argparse.ArgumentParser(description="Extract Mugen Characters for ArcadeMatrix")
    parser.add_argument("--src", "-i", dest="src", type=str, required=True, help="Source directory containing Mugen characters")
    parser.add_argument("--dest", "-o", dest="dest", type=str, default="fighters_32", help="Output directory for the generated .fgt files and index (default: ./fighters_32)")
    parser.add_argument("--mode", type=str, choices=['SCALED', 'FULLSIZE'], default='SCALED', 
                        help="SCALED: Resize character to perfectly fit screen height (for standard ESP32). FULLSIZE: Extract at 1:1 original scale (for RPi or ESP32-S3 with PSRAM).")
    parser.add_argument("--scale", "--scaling", dest="scale", type=float, default=None,
                        help="Custom scaling factor (e.g. 0.5 for 50%%, 0.8, 2.0). Overrides default SCALED/FULLSIZE mode calculations when specified.")
    parser.add_argument("--compress", action="store_true", help="Compress the output .fgt files using gzip (.fgt.gz). Ideal for RPi to save space.")
    parser.add_argument("--workers", "-j", type=int, default=default_workers, 
                        help=f"Number of parallel worker processes (default: {default_workers} = CPU cores / 2)")
    args = parser.parse_args()

    # Set global options for compatibility
    global EXTRACT_MODE, CUSTOM_SCALE, COMPRESS_FGT
    EXTRACT_MODE = args.mode
    CUSTOM_SCALE = args.scale
    COMPRESS_FGT = args.compress

    src_dir = args.src
    target_h = 64 if "64" in args.dest else 32
    out_dirs = [
        (args.dest, target_h)
    ]
    
    workers = args.workers if args.workers and args.workers > 0 else default_workers
    total_cpus = os.cpu_count() or 2
    print(f"Parallel Processing: using {workers} worker processes ({total_cpus} CPUs / 2)")
    
    if glob.glob(os.path.join(src_dir, "*.def")) or glob.glob(os.path.join(src_dir, "*.DEF")):
        chars = [src_dir]
    else:
        chars = [os.path.join(src_dir, d) for d in sorted(os.listdir(src_dir)) if os.path.isdir(os.path.join(src_dir, d))]
    
    start_time = time.time()
    if CUSTOM_SCALE:
        print(f"Starting extraction in mode: {EXTRACT_MODE} with custom scale: {CUSTOM_SCALE}")
    else:
        print(f"Starting extraction in mode: {EXTRACT_MODE}")
    
    for out_dir, target_h in out_dirs:
        TARGET_HEIGHT = target_h
        os.makedirs(out_dir, exist_ok=True)
        print(f"\n--- Extracting for TARGET_HEIGHT={TARGET_HEIGHT} (Output: {out_dir}) ---")
        
        success_count = 0
        index_data = {}
        
        tasks = [
            (char_dir, out_dir, TARGET_HEIGHT, EXTRACT_MODE, CUSTOM_SCALE, COMPRESS_FGT)
            for char_dir in chars
        ]
        
        with concurrent.futures.ProcessPoolExecutor(max_workers=workers) as executor:
            futures = {executor.submit(process_character_task, task): task[0] for task in tasks}
            for i, future in enumerate(concurrent.futures.as_completed(futures), 1):
                char_name, result = future.result()
                if result:
                    success_count += 1
                    index_data[char_name] = result
                    print(f"[{i}/{len(chars)}] Processed: {char_name} (H: {result['height']}, Ground: {result['ground_y']})")
                else:
                    print(f"[{i}/{len(chars)}] Skipped: {char_name}")
                
        # Sort index deterministically
        sorted_index = dict(sorted(index_data.items()))
        
        with open(os.path.join(out_dir, "index.json"), "w") as f:
            json.dump(sorted_index, f, indent=4)
            
        with open(os.path.join(out_dir, "index.txt"), "w") as f:
            for name, info in sorted_index.items():
                h = info['height']
                gy = info['ground_y']
                ox = info['origin_x']
                w = info['width']
                hy = info['head_y']
                f.write(f"{name},{h},{gy},{ox},{w},{hy}\n")
                
        elapsed = time.time() - start_time
        print(f"\nSuccessfully exported {success_count}/{len(chars)} characters for H={TARGET_HEIGHT} in {elapsed:.1f}s using {workers} parallel workers.")
