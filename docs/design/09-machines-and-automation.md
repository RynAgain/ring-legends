# Machines and automation

In DF, machines mostly pump water and drop rocks. Here they do real work, and they are how a colony grows past the point where hand labour becomes a slog.

## Power

| Source | Notes |
|---|---|
| Water wheel | Needs flowing water (from the fluid sim) |
| Windmill | Output follows the weather sim |
| Animal treadmill | Needs fed animals |
| Ley engine | Late game. Needs a ley site and a Deepstone or Embers caster to start |

Power moves along axles and gears as a network. The overlay shows supply, demand and where it is lost.

## Machines that do jobs

| Machine | Replaces |
|---|---|
| Conveyor and chute | Hauling along fixed routes |
| Mill, saw, trip-hammer | Grinding, cutting planks, basic forging. Faster than hand work, lower quality cap |
| Bellows | Fuel-efficient furnaces |
| Pumps and sluice gates | Irrigation, cooling, moats |
| Lift | Moving goods and people between z-levels |
| Traps and gates | Defence, driven by the same logic network |

## Logic

Levers, pressure plates and simple sensors (stockpile full, enemy in zone, water level) wire into machines. That gives automation without a programming language: "when the grain bin is full, stop the mill".

## Rules

- Machines never act on hidden state. Every machine's inspect panel shows input, output, power and why it is stopped.
- Machines are entities in the same job and item systems, so performance rules (see 07) apply.
