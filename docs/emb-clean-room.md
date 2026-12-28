# Reading Wilcom EMB files: legal check and clean-room procedure

Status (3 Dec 2026): **step 1 (container) built; stitch data not read yet.**
StitchForge opens the EMB's compound-file container (public MS-CFB format):
`stitchforge inspect file.emb` lists its streams and standard summary
properties, and the Design library shows the preview picture when one is
stored in a standard image format. It does not decode Wilcom's design data. This note records what was checked
before any EMB work starts. It is not legal advice; have a lawyer confirm
before any EMB reader ships.

## What was checked

1. **Wilcom's EmbroideryStudio licence** (wilcom.com/terms-and-conditions/embroiderystudio):
   - It forbids copying, adapting, reverse engineering, decompiling or
     disassembling *the software* (clause 4.2(c)).
   - It limits use to processing the customer's own data for its normal
     business (4.2(a)).
   - It is governed by New South Wales law (29.1).
   - No clause mentions file formats, the designs users make, or competing
     products.
2. **WilcomWorkspace (web app) licence** (wilcom.com/terms-and-conditions/workspace):
   - It forbids reverse engineering "any part of the Website, Application or
     any Wilcom Intellectual Property".
   - That is broader than the EmbroideryStudio licence, so **nobody working
     on this uses WilcomWorkspace or TrueSizer** for any part of it.
3. **Law on interoperability:**
   - United States: courts have treated reverse engineering for
     interoperability as fair use (Sega v. Accolade, Atari v. Nintendo), and
     DMCA §1201(f) allows circumvention for interoperability.
   - European Union: the Software Directive has a decompilation exception for
     interoperability.
   - These cover studying how *files* are laid out much more comfortably than
     taking apart a program.
4. **The design files themselves** belong to the shops that made them, not to
   Wilcom. A shop can let us study its own EMB files.

**Conclusion:** no blocking legal issue was found for working out the EMB
layout from files alone, provided the rules below are kept. Remaining risks
for a lawyer to confirm:
- whether a licensee making *new* test files in EmbroideryStudio for this
  purpose is "normal business" under clause 4.2(a);
- anti-circumvention, if the stitch or object data turns out to be encrypted
  rather than just compressed;
- trademark wording when we say "opens EMB".

## Rules

1. **Never** run, decompile, disassemble, trace, debug or inspect Wilcom
   software, its DLLs, fonts or installers, or its web apps. No help files,
   SDKs or leaked material either.
2. Study **only EMB files** that their owner has given permission for, plus
   stitch copies (DST/PES) of the same designs that the owner exported.
   Prefer files that already exist over new ones made for the purpose.
3. Two roles:
   - **Researcher:** studies the files and writes a plain-language format
     spec (structure, field meanings, examples as hex dumps of our own
     samples).
   - **Implementer:** writes the reader in StitchForge from that spec only.

   The researcher's notes, tools and samples stay out of the StitchForge
   repo; only the spec goes in.
4. No client artwork is committed or shared: the samples stay with the shop
   that owns them.
5. Keep a dated log of what was studied and how, so independent creation can
   be shown later.

## Plan

1. **Container.** EMB files are Microsoft compound files with streams such
   as `Contents`, `DESIGN_ICON`, `SummaryInformation` and `DesignDocument`.
   The container format is publicly documented by Microsoft (MS-CFB). First
   step: list the streams and read the preview/summary, so the Design library
   can show EMB thumbnails and names.
2. **Stitch data.** Compare an EMB's streams with the DST/PES the owner
   exported from it, to find the stitch list. That gives "open EMB as
   stitches" (then StitchForge's own stitches-to-objects step).
3. **Objects.** Outlines, stitch types, lettering and settings. This is the
   hard part, with no guarantee; only start once step 2 works.
4. Lawyer review before shipping anything beyond step 1.

**Needed for step 2:** EMB files whose owner agrees in writing, each with a
DST and PES exported from the same design, and a short note of what each
design contains (stitch types, lettering). The comparison set
(docs/comparison-set.md) is the planned source: Tim's own art, digitized
professionally, with the digitizer's written OK to study their EMB files.

**Why EMB matters for the comparison set:** the DST/PES already give the
digitizer's stitches, and `stitchforge compare` measures against them now.
The EMB would add *why*: object outlines, stitch types and settings
(density, underlay, compensation), which is what turns into StitchForge
rules. That is step 3, the hardest step, with no guarantee it can be read.

**Research kit:** kept outside the repo (`emb-research/pair_study.py` with
its own README and dated study log). It lists streams, unpacks compressed
data and searches for the DST's stitch moves in common number formats.

**Roles in practice:** the researcher and implementer should be different
people or sessions. The researcher runs the kit on the samples and writes
`docs/emb-format.md` (plain-language spec, examples from our own samples
only); the implementer works from that spec alone.
