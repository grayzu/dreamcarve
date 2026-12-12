# Profile

A **Profile** cuts along an outline: to cut a part out of the stock, or
a hole through it. Cut **On line**, it also follows an open path, such
as a groove or a saw cut. To follow a line with the bit's center on it,
with no entry and no tabs, use [Engrave](engrave.md) instead.

![The plaque's Cut out Profile in the Inspector: Targets outline, Tool 1/4 end mill (T1), Side Outside, Depth 12 mm, Tab request on with Place tabs beside it, Placement Count and Count 4; the Depth group open with Step-down showing "tool's: 4 mm", Depth passes Even and Through-cut allowance 0.2 mm; and the closed groups Strategy "Climb, start auto, last pass off", Entry and leads "Ramp 15°, lead", Corners and tabs and Order "Full depth first"; on the Viewport the orange cut runs round the outline with four white tab marks](figures/app/op-profile.png)

## Add one

1. Select the shapes to cut on the **Design** step: the part's outline
   and its holes, or the open paths.
2. On the **Operations** step, click **Add ▸ Profile**.
3. Check the **Tool**: Outside, Inside, Left and Right need a flat end
   mill.
4. Set the **Depth**. It says **Required** until you do. For a cut-out,
   click **Through** under the field.

The new Profile cuts outside the line, climbing, comes down on a 15°
ramp, and asks for four tabs. [Operations in the
app](operations.md#the-editor) explains the editor that all operations
share.

## Settings that matter

- **Side**: where the bit runs. See [Choose the side](#choose-the-side).
- **Depth**: a number, or **Through** to cut right through the stock,
  however thick you measure it. [Depths](../concepts/depths.md) explains
  the choices.
- **Through-cut allowance** (Depth group): how far a through cut goes
  past the stock bottom, into the spoilboard. Plywood often leaves a
  thin skin of fibers at 0; 0.2 mm is usual. A line under **Depth** says
  where a through cut goes.
- **Step-down** (Depth group): the most cut in one pass. Leave it empty
  to use the tool's, shown in gray.
- **Tab request**: tabs to hold the part once it is cut free. See
  [Hold the part](#hold-the-part).
- **Entry** (Entry and leads group): how the bit gets down to each
  pass. The 15° **Ramp** is easiest on the bit; **Plunge** goes straight
  down and leaves a mark on the wall.

## Choose the side

The bit has a width, so its center cannot follow the line you drew.
**Side** says where its edge runs:

| Side | Use it for | The bit runs |
| --- | --- | --- |
| **Outside** | cutting a part out | outside the line: the part keeps its size |
| **Inside** | cutting a hole or an opening | inside the line: the hole keeps its size |
| **On line** | a groove, or an open path | centered on the line, one bit wide |
| **Left**, **Right** | one edge of a part drawn as an open path | beside the path, as seen from its first point to its last |

Inside and outside are measured from the part, not from each shape. A
ring cut **Outside** has its outer circle cut on the outside and its
hole on the inside, so both edges keep the size you drew. [Shapes,
holes and islands](../concepts/shapes-holes-islands.md) explains why.

## Hold the part

A through cut frees the part on its last pass. Tabs are small bridges
of stock that the cut rises over, so the part stays put until you saw
them through.

1. Leave **Tab request** on and set its **Count**, or set **Placement**
   to **Distances**.
2. Click **Place tabs** beside it to turn the request into tabs you can
   see and drag along the outline.

[Tabs](tabs.md) covers placing, moving and sizing them. Holes get no
tabs unless you turn on **On holes**, so their slugs come loose.

## Cleaner walls and corners

Every pass cuts the finished wall, so each one can leave a faint step.
Three settings help:

- **Last pass** (Strategy group): every pass but the last stays a little
  off the wall, by **Stock to leave**, and the last pass takes that skin
  off at full depth. 0.2 to 0.5 mm is usual.
- **Lead** (Entry and leads group): the bit arrives on, and leaves by,
  a short arc in the waste, so it never starts or stops against the
  wall.
- **Start point** (Strategy group): where each outline's cut starts.
  Choose **Near a point**, click **Pick on the view**, and click the
  Viewport where nobody will see the mark.

A round bit cannot cut a square inside corner. **Corner relief** (Corners
and tabs group) cuts a notch into each such corner, so a square part
fits the hole: **Dogbone** for joints, where neither wall shows, and
**T-bone** to keep one visible face straight.

## Put it last

A Profile that cuts a part free should be the last operation on that
part. Pockets, holes and carving go before it, while the stock is still
held all round. DreamCarve warns you when a later operation cuts inside
a part an earlier Profile has freed, or deep inside one held only by
tabs. [Machining order and cut order](machining-order.md) explains how
to order the list.

## Check it

The Viewport draws the cut in the operation's color, with a mark at each
tab. Look at it on the **Simulate** step before you export. The
messages you are most likely to see:

- *The tool paths of … and … cut into each other*: two shapes are closer
  than the bit is wide, so cutting one gouges the other. Move them apart
  or use a smaller bit.
- *… the band between them is … wide, narrower than its … tool*: an error.
  A ring, or a band between an outline and an island, is too thin for
  the bit. Use a smaller bit, or a [Pocket](pocket.md).
- *Tool … does not fit*: the bit is wider than the shape, which is not
  cut.
- *… is an open path*: Inside and Outside skip open paths. Cut them On
  line, Left or Right.

## If something goes wrong

| You see | What to do |
| --- | --- |
| A thin skin left at the bottom | Set the depth to **Through** and give it a through-cut allowance |
| The part moved on the last pass | Add tabs, or make them taller or wider |
| The part comes out too small or too large | Check **Side**: Outside for a part, Inside for a hole |
| A mark on the wall where the cut began | Use a ramp entry and a lead, or move the start point |
| Round inside corners | Turn on **Corner relief** |

## From the command line

`dreamcarve init` writes one Profile that cuts every closed shape; no command
adds another. Set its fields in the project file.

| In the app | Command |
| --- | --- |
| **Place tabs** | `dreamcarve tabs place <dcv> <op>` |
| See the toolpath | `dreamcarve check <dcv> --preview <svg>` |
| **Export G-code** | `dreamcarve export <dcv>` |

Every setting, with its file key, how the cut is made and every
message, is in the [Profile settings](../reference/operations/profile.md)
reference.
