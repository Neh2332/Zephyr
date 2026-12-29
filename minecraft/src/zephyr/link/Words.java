package zephyr.link;

import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.function.Predicate;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Stream;

final class Words {
    record Ask(String verb, int count, String rest) {}

    private static final List<String> NUMBERS = List.of("zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve");
    private static final Map<String, String> VERBS = Map.ofEntries(
        Map.entry("make", "get"), Map.entry("craft", "get"), Map.entry("smelt", "get"), Map.entry("obtain", "get"), Map.entry("gather", "mine"), Map.entry("collect", "mine"),
        Map.entry("dig", "mine"), Map.entry("chop", "mine"), Map.entry("break", "mine"), Map.entry("attack", "kill"), Map.entry("fight", "kill"), Map.entry("hunt", "kill"),
        Map.entry("goto", "go"), Map.entry("walk", "go"), Map.entry("run", "go"), Map.entry("move", "go"), Map.entry("travel", "go"), Map.entry("wear", "equip"), Map.entry("hold", "equip"),
        Map.entry("cancel", "stop"), Map.entry("halt", "stop"), Map.entry("pause", "stop"), Map.entry("status", "state"), Map.entry("inventory", "state"), Map.entry("deposit", "store"),
        Map.entry("chat", "say"), Map.entry("turn", "look"), Map.entry("throw", "drop"), Map.entry("remember", "save"), Map.entry("harvest", "farm"));
    private static final Pattern COUNT = Pattern.compile("^(?:(\\d{1,4})(?!\\S)|(a few|a couple|a stack|a dozen|half a stack|an?|some|" + String.join("|", NUMBERS) + ")\\b)\\s*(?:pieces? |blocks? |stacks? )?(?:of )?(?:the )?(.*)$");
    private static final Map<String, String> ALIAS = Map.ofEntries(
        Map.entry("iron", "iron_ingot"), Map.entry("gold", "gold_ingot"), Map.entry("copper", "copper_ingot"), Map.entry("netherite", "netherite_ingot"), Map.entry("lapis", "lapis_lazuli"),
        Map.entry("workbench", "crafting_table"), Map.entry("table", "crafting_table"), Map.entry("steak", "cooked_beef"), Map.entry("pearl", "ender_pearl"), Map.entry("glass_block", "glass"),
        Map.entry("redstone_dust", "redstone"), Map.entry("raw_beef", "beef"), Map.entry("raw_chicken", "chicken"), Map.entry("seed", "wheat_seeds"), Map.entry("wool", "white_wool"), Map.entry("cobble", "cobblestone"));
    private static final Map<String, String> DUG = Map.of("iron", "raw_iron", "gold", "raw_gold", "copper", "raw_copper", "stone", "cobblestone", "grass", "dirt", "clay", "clay_ball");

    static Ask ask(String said) {
        String text = said.toLowerCase(Locale.ROOT).strip().replaceAll("[.!?]+$", "").replaceAll("\\s+", " ");
        String verb = text.split(" ", 2)[0];
        String rest = text.substring(verb.length()).strip();
        if (verb.equals("follow") || text.startsWith("come to")) return new Ask("follow", 0, rest.replaceFirst("^to ", ""));
        if (text.startsWith("pick up")) return new Ask("mine", 0, text.substring(7).strip());
        verb = VERBS.getOrDefault(verb, verb);
        if (verb.equals("say")) return new Ask(verb, 0, said.strip().substring(said.strip().indexOf(' ') + 1));
        if (verb.equals("go") || verb.equals("look") || verb.equals("save")) return new Ask(verb, 0, rest);
        rest = rest.replaceFirst("^(?:me|us|down) ", "").replaceFirst("^(?:the|my|full|all) ", "");
        Matcher found = COUNT.matcher(rest);
        if (!found.matches()) return new Ask(verb, 0, rest);
        String word = found.group(2);
        int count = word == null ? Integer.parseInt(found.group(1)) : switch (word) {
            case "a", "an" -> 1;
            case "some" -> 0;
            case "a few" -> 4;
            case "a couple" -> 2;
            case "a dozen" -> 12;
            case "a stack" -> 64;
            case "half a stack" -> 32;
            default -> NUMBERS.indexOf(word);
        };
        return new Ask(verb, count, found.group(3).strip());
    }

    static List<List<String>> items(String words, boolean dug, Predicate<String> real) {
        String id = words.strip().replaceAll("[\\s-]+", "_");
        List<String> parts = switch (one(id)) {
            case "iron_armor", "gold_armor", "golden_armor", "diamond_armor", "copper_armor", "leather_armor", "iron_armour", "diamond_armour" -> List.of("helmet", "chestplate", "leggings", "boots");
            case "iron_tool", "gold_tool", "golden_tool", "diamond_tool", "copper_tool", "stone_tool", "wooden_tool", "wood_tool" -> List.of("pickaxe", "axe", "shovel", "sword");
            default -> List.of();
        };
        if (!parts.isEmpty()) {
            List<List<String>> out = new ArrayList<>();
            for (String part : parts) out.add(List.of(name(id.substring(0, id.indexOf('_') + 1) + part, real)));
            return out;
        }
        String single = one(id);
        if (single.equals("wood") || single.equals("log") || single.equals("tree") || single.equals("wood_log")) return List.of(Plan.LOGS);
        if (single.equals("plank") || single.equals("wood_plank") || single.equals("wooden_plank")) return List.of(Plan.PLANKS);
        if (single.equals("bed")) return List.of(List.of("white_bed"));
        String bare = single.replaceFirst("_ore$", "");
        if (dug && DUG.containsKey(bare)) return List.of(List.of(DUG.get(bare)));
        if (dug && single.endsWith("_ore")) return List.of(List.of(name(bare, real)));
        return List.of(List.of(name(id, real)));
    }

    static String name(String words, Predicate<String> real) {
        String id = words.strip().toLowerCase(Locale.ROOT).replaceAll("[\\s-]+", "_").replaceFirst("_pick(axe)?s?$", "_pickaxe");
        List<String> tries = new ArrayList<>();
        for (String one : List.of(id, one(id), id.replaceFirst("ves$", "f"), id.replaceFirst("es$", ""))) {
            if (ALIAS.containsKey(one)) tries.add(ALIAS.get(one));
            tries.add(one);
            tries.add(one.replaceFirst("^wood_", "wooden_"));
            tries.add(one.replaceFirst("^gold_", "golden_"));
        }
        return tries.stream().filter(real).findFirst().orElseThrow(() -> new Plan.Cannot("Minecraft has nothing called " + words.replace('_', ' ')));
    }

    static String known(String said, Predicate<String> real) {
        String id = said.strip().replace(' ', '_');
        return Stream.of(id, id.replaceFirst("s$", ""), one(id), id.replaceFirst("ves$", "f"), id.replaceFirst("men$", "man"), id.replaceFirst("es$", "")).filter(real).findFirst().orElse(null);
    }

    static String one(String id) {
        if (id.endsWith("ies") && id.length() > 4) return id.substring(0, id.length() - 3) + "y";
        return id.endsWith("s") && !id.endsWith("ss") ? id.substring(0, id.length() - 1) : id;
    }

    static String list(Collection<String> parts) {
        return parts.isEmpty() ? "nothing" : String.join(", ", parts);
    }
}
