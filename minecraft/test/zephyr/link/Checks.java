package zephyr.link;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

public final class Checks {
    static final List<Plan.Make> ALL = new ArrayList<>();

    static void make(String result, int count, boolean table, boolean smelt, List<?>... parts) {
        List<List<String>> all = new ArrayList<>();
        for (List<?> part : parts) all.add(part.stream().map(Object::toString).toList());
        ALL.add(new Plan.Make(result, count, all, table, smelt, null));
    }

    static List<String> plan(String item, int count, Map<String, Integer> have, Set<String> near) {
        return new Plan(ALL).steps(List.of(item), count, have, near).stream().map(Plan.Step::words).toList();
    }

    static void same(Object got, Object want) {
        if (!got.equals(want)) throw new AssertionError("\n got " + got + "\nwant " + want);
    }

    public static void main(String[] args) {
        for (String wood : Plan.WOODS) make(wood + "_planks", 4, false, false, List.of(wood + "_log"));
        List<String> p = Plan.PLANKS, stick = List.of("stick"), stone = List.of("cobblestone"), iron = List.of("iron_ingot");
        make("stick", 4, false, false, p, p);
        make("crafting_table", 1, false, false, p, p, p, p);
        make("furnace", 1, true, false, stone, stone, stone, stone, stone, stone, stone, stone);
        make("wooden_pickaxe", 1, true, false, p, p, p, stick, stick);
        make("stone_pickaxe", 1, true, false, stone, stone, stone, stick, stick);
        make("iron_pickaxe", 1, true, false, iron, iron, iron, stick, stick);
        make("iron_ingot", 1, false, true, List.of("raw_iron"));
        make("iron_ingot", 9, false, false, List.of("iron_block"));
        make("iron_block", 1, true, false, iron, iron, iron, iron, iron, iron, iron, iron, iron);
        make("charcoal", 1, false, true, Plan.LOGS);

        for (String wood : List.of("oak", "spruce", "cherry")) {
            same(play("iron_pickaxe", 1, new HashMap<>(), wood) <= 16, true);
            same(play("iron_ingot", 20, new HashMap<>(Map.of("iron_block", 1)), wood) <= 16, true);
            same(play("stick", 64, new HashMap<>(Map.of("birch_log", 1)), wood) <= 8, true);
        }
        same(plan("iron_ingot", 9, Map.of("iron_block", 1), Set.of()), List.of("crafting 9 iron ingot"));
        same(plan("stick", 4, Map.of("spruce_log", 1), Set.of()), List.of("crafting 4 spruce planks", "crafting 4 stick"));
        same(plan("iron_ingot", 2, Map.of("raw_iron", 2, "coal", 1), Set.of("furnace")), List.of("smelting 2 iron ingot"));
        try {
            plan("elytra", 1, Map.of(), Set.of());
            throw new AssertionError("elytra has no recipe");
        } catch (Plan.Cannot expected) {
            same(expected.getMessage(), "I don't know a way to get elytra");
        }

        same(Words.ask("Get me an iron pickaxe."), new Words.Ask("get", 1, "iron pickaxe"));
        same(Words.ask("chop some wood"), new Words.Ask("mine", 0, "wood"));
        same(Words.ask("mine 10 diamonds"), new Words.Ask("mine", 10, "diamonds"));
        same(Words.ask("craft a stack of torches"), new Words.Ask("get", 64, "torches"));
        same(Words.ask("go to 100 64 -20"), new Words.Ask("go", 0, "to 100 64 -20"));
        same(Words.ask("say Hello There"), new Words.Ask("say", 0, "Hello There"));
        same(Words.ask("kill three cows"), new Words.Ask("kill", 3, "cows"));
        same(Words.ask("get anvil"), new Words.Ask("get", 0, "anvil"));
        Set<String> real = Set.of("torch", "iron_pickaxe", "golden_sword", "bookshelf", "iron_helmet", "iron_chestplate", "iron_leggings", "iron_boots", "raw_iron", "iron_ingot", "diamond", "glass", "chest");
        same(Words.items("torches", false, real::contains), List.of(List.of("torch")));
        same(Words.items("iron pick", false, real::contains), List.of(List.of("iron_pickaxe")));
        same(Words.items("gold sword", false, real::contains), List.of(List.of("golden_sword")));
        same(Words.items("bookshelves", false, real::contains), List.of(List.of("bookshelf")));
        same(Words.items("iron armor", false, real::contains).size(), 4);
        same(Words.items("iron ore", true, real::contains), List.of(List.of("raw_iron")));
        same(Words.items("iron", false, real::contains), List.of(List.of("iron_ingot")));
        same(Words.items("wood", true, real::contains), List.of(Plan.LOGS));
        Set<String> mobs = Set.of("zombie", "wolf", "enderman", "witch", "cow", "silverfish");
        for (var said : Map.of("zombies", "zombie", "wolves", "wolf", "endermen", "enderman", "witches", "witch", "cows", "cow", "silverfish", "silverfish").entrySet()) same(Words.known(said.getKey(), mobs::contains), said.getValue());
        System.out.println("Checks OK");
    }

    static int play(String item, int count, Map<String, Integer> hand, String wood) {
        Set<String> near = new HashSet<>();
        Plan plan = new Plan(ALL);
        for (int turn = 0; turn < 60; turn++) {
            if (hand.getOrDefault(item, 0) >= count) return turn;
            Plan.Step step = plan.steps(List.of(item), count, hand, near).getFirst();
            if (step.make() == null) {
                Plan.Dig dig = step.dig();
                if (Plan.PICKS.get(dig.tier()).stream().noneMatch(t -> hand.getOrDefault(t, 0) > 0) && dig.tier() > 0) throw new AssertionError("no tool for " + step.words());
                hand.merge(dig == Plan.ANY_LOG ? wood + "_log" : dig.yields().getFirst(), step.count(), Integer::sum);
                continue;
            }
            for (String station : List.of(step.make().table() ? "crafting_table" : "", step.make().smelt() ? "furnace" : ""))
                if (!station.isEmpty() && near.add(station)) spend(hand, List.of(station), step);
            for (int i = 0; i < step.count(); i++) for (List<String> part : step.make().parts()) spend(hand, part, step);
            if (step.make().smelt()) for (int i = 0; i < (step.count() + 7) / 8; i++) spend(hand, Plan.COAL, step);
            hand.merge(step.item(), step.count() * step.make().count(), Integer::sum);
        }
        throw new AssertionError("never finished " + item + " " + hand);
    }

    static void spend(Map<String, Integer> hand, List<String> options, Plan.Step step) {
        String one = options.stream().filter(o -> hand.getOrDefault(o, 0) > 0).findFirst().orElseThrow(() -> new AssertionError(step.words() + " needs " + options + " but has " + hand));
        hand.merge(one, -1, Integer::sum);
    }
}
