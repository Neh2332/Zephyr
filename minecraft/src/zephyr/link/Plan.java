package zephyr.link;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

final class Plan {
    record Make(String result, int count, List<List<String>> parts, boolean table, boolean smelt, Object recipe) {}
    record Dig(String name, List<String> blocks, List<String> mobs, List<String> yields, int tier, double cost) {}
    record Step(Dig dig, Make make, String item, int count) {
        String words() {
            String what = item.replace('_', ' ');
            if (make == null) return (dig.mobs().isEmpty() ? "collecting " : "hunting for ") + count + " " + what;
            return (make.smelt() ? "smelting " : "crafting ") + count * make.count() + " " + what;
        }
    }
    static final class Cannot extends RuntimeException {
        Cannot(String why) { super(why); }
    }

    static final List<String> COAL = List.of("coal", "charcoal");
    static final List<List<String>> PICKS = List.of(
        List.of(),
        List.of("wooden_pickaxe", "stone_pickaxe", "copper_pickaxe", "golden_pickaxe", "iron_pickaxe", "diamond_pickaxe", "netherite_pickaxe"),
        List.of("stone_pickaxe", "copper_pickaxe", "iron_pickaxe", "diamond_pickaxe", "netherite_pickaxe"),
        List.of("iron_pickaxe", "diamond_pickaxe", "netherite_pickaxe"),
        List.of("diamond_pickaxe", "netherite_pickaxe"));
    static final List<String> WOODS = List.of("oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak");
    static final List<String> LOGS = WOODS.stream().map(w -> w + "_log").toList();
    static final List<String> PLANKS = WOODS.stream().map(w -> w + "_planks").toList();
    static final Map<String, Dig> DIGS = digs();
    static final Dig ANY_LOG = new Dig("log", LOGS, List.of(), LOGS, 0, 2);

    final Map<String, List<Make>> makes = new HashMap<>();
    private final Map<String, Double> cost = new HashMap<>();

    Plan(Collection<Make> all) {
        for (Make m : all) makes.computeIfAbsent(m.result(), k -> new ArrayList<>()).add(m);
        DIGS.forEach((item, dig) -> cost.put(item, dig.cost()));
        for (boolean moved = true; moved; ) {
            moved = false;
            for (Make m : all) {
                double c = price(m);
                if (c < cost.getOrDefault(m.result(), Double.MAX_VALUE) - 1e-9) {
                    cost.put(m.result(), c);
                    moved = true;
                }
            }
        }
    }

    private double price(Make m) {
        double sum = m.smelt() ? 1 : 0.1;
        for (List<String> part : m.parts()) {
            double least = Double.POSITIVE_INFINITY;
            for (String one : part) least = Math.min(least, cost.getOrDefault(one, Double.POSITIVE_INFINITY));
            sum += least;
        }
        return sum / m.count();
    }

    boolean known(String item) {
        return cost.containsKey(item);
    }

    List<Step> steps(List<String> wanted, int count, Map<String, Integer> have, Set<String> near) {
        Run run = new Run(have, near);
        run.take(wanted, count);
        return run.steps;
    }

    List<Step> tool(int tier, Map<String, Integer> have, Set<String> near) {
        Run run = new Run(have, near);
        run.pick(tier);
        return run.steps;
    }

    private final class Run {
        final Map<String, Integer> hand;
        final Set<String> near;
        final Set<String> busy = new HashSet<>();
        final List<Step> steps = new ArrayList<>();

        Run(Map<String, Integer> have, Set<String> near) {
            hand = new HashMap<>(have);
            this.near = new HashSet<>(near);
        }

        int held(String item) {
            return hand.getOrDefault(item, 0);
        }

        void take(List<String> options, int count) {
            count = use(options, count);
            for (String one : options) {
                if (count == 0) return;
                count -= fromHand(one, count);
            }
            if (count == 0) return;
            String best = null;
            for (String one : options)
                if (!busy.contains(one) && cost.containsKey(one) && (best == null || cost.get(one) < cost.get(best))) best = one;
            if (best == null) throw new Cannot("I don't know a way to get " + options.getFirst().replace('_', ' '));
            produce(best, count, options.size() > 1);
            hand.merge(best, -count, Integer::sum);
        }

        int use(List<String> options, int count) {
            for (String one : options) {
                int used = Math.min(held(one), count);
                if (used > 0) hand.merge(one, -used, Integer::sum);
                count -= used;
            }
            return count;
        }

        int fromHand(String item, int count) {
            int got = 0;
            for (Make m : makes.getOrDefault(item, List.of())) {
                if (m.table() && !near.contains("crafting_table") && held("crafting_table") == 0) continue;
                if (m.smelt() && COAL.stream().allMatch(c -> held(c) == 0)) continue;
                int times = ready(m, (count - got + m.count() - 1) / m.count());
                if (times == 0) continue;
                craft(m, times);
                int used = Math.min(count - got, times * m.count());
                hand.merge(item, -used, Integer::sum);
                got += used;
            }
            return got;
        }

        int ready(Make m, int most) {
            Map<String, Integer> left = new HashMap<>(hand);
            for (int times = 0; times < most; times++)
                for (List<String> part : m.parts()) {
                    String one = part.stream().filter(p -> left.getOrDefault(p, 0) > 0).findFirst().orElse(null);
                    if (one == null) return times;
                    left.merge(one, -1, Integer::sum);
                }
            return most;
        }

        void produce(String item, int count, boolean any) {
            Dig dig = DIGS.get(item);
            Make make = null;
            for (Make m : makes.getOrDefault(item, List.of()))
                if (price(m) < Double.POSITIVE_INFINITY && (make == null || price(m) < price(make))) make = m;
            if (dig != null && (make == null || dig.cost() <= price(make))) {
                pick(dig.tier());
                gather(any && LOGS.contains(item) ? ANY_LOG : dig, item, count);
                hand.merge(item, count, Integer::sum);
                return;
            }
            if (make == null) throw new Cannot("I don't know a way to get " + item.replace('_', ' '));
            busy.add(item);
            craft(make, (count + make.count() - 1) / make.count());
            busy.remove(item);
        }

        void craft(Make m, int times) {
            if (m.table()) station("crafting_table");
            if (m.smelt()) station("furnace");
            Map<List<String>, Integer> parts = new LinkedHashMap<>();
            for (List<String> part : m.parts()) parts.merge(part, times, Integer::sum);
            parts.forEach(this::take);
            if (m.smelt()) fuel(times);
            Step last = steps.isEmpty() ? null : steps.getLast();
            if (last != null && last.make() == m) steps.set(steps.size() - 1, new Step(null, m, m.result(), last.count() + times));
            else steps.add(new Step(null, m, m.result(), times));
            hand.merge(m.result(), times * m.count(), Integer::sum);
        }

        void fuel(int items) {
            int left = use(COAL, (items + 7) / 8);
            if (left > 0) take(List.of("coal"), left);
        }

        void station(String name) {
            if (!near.add(name)) return;
            take(List.of(name), 1);
        }

        void pick(int tier) {
            List<String> fit = PICKS.get(tier);
            if (tier == 0 || fit.stream().anyMatch(p -> held(p) > 0)) return;
            produce(fit.getFirst(), 1, false);
        }

        void gather(Dig dig, String item, int count) {
            for (int i = 0; i < steps.size(); i++) {
                Step s = steps.get(i);
                if (s.dig() != null && s.dig().name().equals(dig.name())) {
                    steps.set(i, new Step(dig, null, s.item(), s.count() + count));
                    return;
                }
            }
            steps.add(new Step(dig, null, dig == ANY_LOG ? "log" : item, count));
        }
    }

    private static Map<String, Dig> digs() {
        Map<String, Dig> out = new LinkedHashMap<>();
        for (String log : LOGS) dig(out, log, 2, 0, log);
        dig(out, "cobblestone", 1, 1, "stone", "cobblestone");
        dig(out, "cobbled_deepslate", 4, 1, "deepslate", "cobbled_deepslate");
        dig(out, "coal", 3, 1, "coal_ore", "deepslate_coal_ore");
        dig(out, "raw_copper", 4, 2, "copper_ore", "deepslate_copper_ore");
        dig(out, "raw_iron", 6, 2, "iron_ore", "deepslate_iron_ore");
        dig(out, "raw_gold", 15, 3, "gold_ore", "deepslate_gold_ore");
        dig(out, "lapis_lazuli", 12, 2, "lapis_ore", "deepslate_lapis_ore");
        dig(out, "redstone", 12, 3, "redstone_ore", "deepslate_redstone_ore");
        dig(out, "diamond", 40, 3, "diamond_ore", "deepslate_diamond_ore");
        dig(out, "emerald", 90, 3, "emerald_ore", "deepslate_emerald_ore");
        dig(out, "quartz", 60, 1, "nether_quartz_ore");
        dig(out, "ancient_debris", 300, 4, "ancient_debris");
        dig(out, "obsidian", 50, 4, "obsidian");
        dig(out, "dirt", 1, 0, "dirt", "grass_block");
        dig(out, "flint", 8, 0, "gravel");
        dig(out, "clay_ball", 4, 0, "clay");
        dig(out, "melon_slice", 8, 0, "melon");
        dig(out, "wheat_seeds", 4, 0, "short_grass", "tall_grass");
        dig(out, "glowstone_dust", 60, 0, "glowstone");
        for (String self : List.of("sand", "red_sand", "gravel", "sugar_cane", "bamboo", "cactus", "pumpkin", "brown_mushroom", "red_mushroom", "dandelion", "poppy", "cornflower", "oxeye_daisy", "azure_bluet", "sunflower", "lilac", "rose_bush", "peony", "lily_of_the_valley"))
            dig(out, self, self.endsWith("sand") || self.equals("gravel") ? 2 : 7, 0, self);
        for (String self : List.of("andesite", "diorite", "granite", "tuff", "calcite", "sandstone", "dripstone_block")) dig(out, self, 3, 1, self);
        for (String self : List.of("netherrack", "blackstone", "basalt", "end_stone")) dig(out, self, 50, 1, self);
        for (String self : List.of("soul_sand", "soul_soil", "nether_wart", "crimson_stem", "warped_stem")) dig(out, self, 60, 0, self);
        hunt(out, "cow", 5, "beef", "leather");
        hunt(out, "pig", 5, "porkchop");
        hunt(out, "sheep", 5, "mutton", "white_wool");
        hunt(out, "chicken", 6, "chicken", "feather");
        hunt(out, "rabbit", 15, "rabbit", "rabbit_hide");
        hunt(out, "spider", 12, "string", "spider_eye");
        hunt(out, "skeleton", 12, "bone", "arrow");
        hunt(out, "zombie", 10, "rotten_flesh");
        hunt(out, "creeper", 16, "gunpowder");
        hunt(out, "squid", 15, "ink_sac");
        hunt(out, "enderman", 60, "ender_pearl");
        hunt(out, "slime", 60, "slime_ball");
        hunt(out, "blaze", 120, "blaze_rod");
        return out;
    }

    private static void dig(Map<String, Dig> out, String item, double cost, int tier, String... blocks) {
        out.put(item, new Dig(item, List.of(blocks), List.of(), List.of(item), tier, cost));
    }

    private static void hunt(Map<String, Dig> out, String mob, double cost, String... items) {
        for (String item : items) out.put(item, new Dig(item, List.of(), List.of(mob), List.of(item), 0, cost));
    }
}
