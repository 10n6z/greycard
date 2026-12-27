# Four lines in any order

Issue 630. §944 fixed the order of the four-line guide: two uprights,
then two levels. Drawn round a window's frame, side, head, side, sill,
the first pair is a side and the head, and the answer was erratic or a
refusal. §944 turned down telling the lines apart by their slant, since
a strong tilt with a turn leans an edge past 45 degrees. The slant is
not needed: the solve itself says which pairs belong together.

## The decision

Four lines can be dealt six ways: three pairings, either pair upright.
We solve all six and keep the one that moves the picture least: the
turn, the shear, and both tilts, in degrees, added up. The tilts are the
ones the lines ask for, before their limit holds them.

**A pairing that puts the horizon on a stroke or behind one is no
answer.** The line through the two vanishing points is the horizon, and
all that was photographed is on one side of it. A side and the head meet
at the window's corner, so a wrong pairing's horizon is the window's own
diagonal, with strokes on both sides. This alone settles any window
drawn as a frame.

**The turn and the shear are not enough.** A corner is a vanishing point
close to the center, which costs tilt and may cost little else. In a
simulation of 20,000 frames a range, the turn and the shear alone chose
wrong for 1 percent of mild frames and 30 percent at the limits. With
the tilts and the horizon there was none wrong within the limits, for
frames and for loose lines, with strokes 3 pixels out. Past them, both
tilts up to 50 degrees, it was 1 loose set in 20,000.

**The order drawn is tried first**, as uprights then levels, and
another has to beat it by a tenth of a degree. So the order that worked
gives the same bits it did, and a turn at its limit either way falls as
drawn.

## What is refused

- Two strokes on one line, any two of the four. In the first two it is
  said at once; later, the first two are kept.
- Four lines all within 20 degrees of each other. A facade's own edges
  keep 29 between some two of them with every setting at its limit.
- Lines that no way of dealing them brings within the turn's and the
  shear's limits, before the horizon.

Two first strokes that cross at the center say nothing as a pair of one
family, but may be an upright and a level, so they are now kept.

The pair guides, Auto, and the solve for one pairing are as they were.

## Not done

- The plate over the picture still asks for the uprights first, and the
  refusal says to draw them first. Both are true but no longer needed.

## Tests

In `geometry.rs`: windows in four places, over turns, tilts, shears,
quarter turns, mirrors, and stretches, in all 24 orders, give back the
settings that made them; uprights then levels match the one pairing's
solve to the bit; and one family, or a line drawn twice, is refused in
every order. In the window's tests, a frame drawn round sets the sliders
that uprights then levels set.
