package zephyr.link;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.TreeMap;
import java.util.function.Predicate;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.ContainerInput;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.CraftingInput;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.crafting.RecipeHolder;
import net.minecraft.world.item.crafting.ShapedRecipe;
import net.minecraft.world.item.crafting.ShapelessRecipe;
import net.minecraft.world.item.crafting.SingleRecipeInput;
import net.minecraft.world.item.crafting.SmeltingRecipe;
import net.minecraft.world.level.ClipContext;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;

final class Hands {
    private static final Set<String> BAD_FOOD = Set.of("rotten_flesh", "spider_eye", "poisonous_potato", "pufferfish", "chicken", "suspicious_stew", "chorus_fruit", "golden_apple", "enchanted_golden_apple");
    private static final List<String> METALS = List.of("leather", "golden", "copper", "chainmail", "turtle", "iron", "diamond", "netherite");
    static final Set<String> JUNK = Set.of("cobblestone", "cobbled_deepslate", "dirt", "gravel", "andesite", "diorite", "granite", "tuff", "netherrack", "rotten_flesh", "sand");

    static String id(ItemStack stack) {
        return BuiltInRegistries.ITEM.getKey(stack.getItem()).getPath();
    }

    static String id(Entity one) {
        return BuiltInRegistries.ENTITY_TYPE.getKey(one.getType()).getPath();
    }

    static String id(BlockState state) {
        return BuiltInRegistries.BLOCK.getKey(state.getBlock()).getPath();
    }

    static Block block(String id) {
        return BuiltInRegistries.BLOCK.getValue(Identifier.withDefaultNamespace(id));
    }

    static boolean real(String id) {
        Identifier key = Identifier.tryParse("minecraft:" + id);
        return key != null && BuiltInRegistries.ITEM.containsKey(key);
    }

    static Map<String, Integer> counts(LocalPlayer me) {
        Map<String, Integer> out = new TreeMap<>();
        for (ItemStack stack : me.getInventory().getNonEquipmentItems()) if (!stack.isEmpty()) out.merge(id(stack), stack.getCount(), Integer::sum);
        return out;
    }

    static int count(LocalPlayer me, Collection<String> items) {
        Map<String, Integer> all = counts(me);
        return items.stream().mapToInt(i -> all.getOrDefault(i, 0)).sum();
    }

    static int find(LocalPlayer me, Predicate<ItemStack> fit) {
        List<ItemStack> all = me.getInventory().getNonEquipmentItems();
        for (int i = 0; i < all.size(); i++) if (!all.get(i).isEmpty() && fit.test(all.get(i))) return i;
        return -1;
    }

    static boolean select(Minecraft mc, LocalPlayer me, int slot) {
        if (slot < 0) return false;
        Inventory bag = me.getInventory();
        if (slot >= 9) {
            int to = bag.getSelectedSlot();
            for (int i = 0; i < 9; i++) if (bag.getItem(i).isEmpty()) to = i;
            if (bag.getItem(to).isDamageableItem()) for (int i = 0; i < 9; i++) if (!bag.getItem(i).isDamageableItem()) to = i;
            if (me.containerMenu != me.inventoryMenu) return false;
            mc.gameMode.handleContainerInput(me.inventoryMenu.containerId, slot, to, ContainerInput.SWAP, me);
            slot = to;
        }
        bag.setSelectedSlot(slot);
        return true;
    }

    static int food(LocalPlayer me) {
        int best = -1;
        float most = 0;
        List<ItemStack> all = me.getInventory().getNonEquipmentItems();
        for (int i = 0; i < all.size(); i++) {
            var food = all.get(i).get(DataComponents.FOOD);
            if (food == null || BAD_FOOD.contains(id(all.get(i))) || food.nutrition() + food.saturation() <= most) continue;
            best = i;
            most = food.nutrition() + food.saturation();
        }
        return best;
    }

    private static double hurt(ItemStack stack) {
        var parts = stack.get(DataComponents.ATTRIBUTE_MODIFIERS);
        double damage = parts == null ? 1 : parts.compute(Attributes.ATTACK_DAMAGE, 1, EquipmentSlot.MAINHAND);
        return id(stack).endsWith("_sword") ? damage * 1.5 : damage;
    }

    static void weapon(Minecraft mc, LocalPlayer me) {
        List<ItemStack> all = me.getInventory().getNonEquipmentItems();
        int best = me.getInventory().getSelectedSlot();
        for (int i = 0; i < all.size(); i++) if (!all.get(i).isEmpty() && hurt(all.get(i)) > hurt(all.get(best)) + 0.01) best = i;
        if (best != me.getInventory().getSelectedSlot()) select(mc, me, best);
    }

    static int better(LocalPlayer me, EquipmentSlot slot) {
        int best = -1, worth = rank(me.getItemBySlot(slot));
        List<ItemStack> all = me.getInventory().getNonEquipmentItems();
        for (int i = 0; i < all.size(); i++) {
            var worn = all.get(i).get(DataComponents.EQUIPPABLE);
            if (worn == null || worn.slot() != slot || !worn.swappable() || rank(all.get(i)) <= worth) continue;
            best = i;
            worth = rank(all.get(i));
        }
        return best;
    }

    private static int rank(ItemStack stack) {
        return stack.isEmpty() ? -1 : METALS.indexOf(id(stack).replaceFirst("_[a-z]+$", ""));
    }

    static void click(Minecraft mc, LocalPlayer me, int slot, int button, ContainerInput how) {
        mc.gameMode.handleContainerInput(me.containerMenu.containerId, slot, button, how, me);
    }

    static int slot(AbstractContainerMenu menu, boolean mine, Predicate<ItemStack> fit) {
        for (Slot one : menu.slots) if (one.container instanceof Inventory == mine && one.hasItem() && fit.test(one.getItem())) return one.index;
        return -1;
    }

    static int put(Minecraft mc, LocalPlayer me, List<String> options, int to, int count) {
        AbstractContainerMenu menu = me.containerMenu;
        int left = count;
        while (left > 0) {
            int from = -1;
            for (Slot one : menu.slots) if (one.container instanceof Inventory && one.getContainerSlot() < 36 && one.hasItem() && options.contains(id(one.getItem()))) from = one.index;
            if (from < 0) break;
            int size = menu.getSlot(from).getItem().getCount();
            click(mc, me, from, 0, ContainerInput.PICKUP);
            if (size <= left) click(mc, me, to, 0, ContainerInput.PICKUP);
            else for (int i = 0; i < left; i++) click(mc, me, to, 1, ContainerInput.PICKUP);
            left -= Math.min(size, left);
            if (!menu.getCarried().isEmpty()) click(mc, me, from, 0, ContainerInput.PICKUP);
            if (!menu.getCarried().isEmpty()) break;
        }
        return count - left;
    }

    static BlockPos near(Minecraft mc, LocalPlayer me, Predicate<String> fit, int wide) {
        BlockPos at = me.blockPosition(), best = null;
        for (BlockPos one : BlockPos.betweenClosed(at.offset(-wide, -8, -wide), at.offset(wide, 8, wide))) {
            BlockState state = mc.level.getBlockState(one);
            if (!state.isAir() && fit.test(id(state)) && (best == null || one.distSqr(at) < best.distSqr(at))) best = one.immutable();
        }
        return best;
    }

    static Set<String> stations(Minecraft mc, LocalPlayer me) {
        Set<String> out = new HashSet<>();
        for (String name : List.of("crafting_table", "furnace")) if (near(mc, me, name::equals, 20) != null) out.add(name);
        return out;
    }

    static BlockHitResult spot(Minecraft mc, LocalPlayer me, boolean two) {
        BlockPos at = me.blockPosition();
        BlockHitResult best = null;
        double least = Double.MAX_VALUE;
        Vec3 eye = me.getEyePosition();
        for (BlockPos one : BlockPos.betweenClosed(at.offset(-3, -2, -3), at.offset(3, 2, 3))) {
            if (!open(mc, one) || !open(mc, one.above()) || !mc.level.getBlockState(one.below()).isSolidRender() || new AABB(one).intersects(me.getBoundingBox())) continue;
            if (two && !twoWide(mc, me, one)) continue;
            Vec3 top = new Vec3(one.getX() + 0.5, one.getY(), one.getZ() + 0.5);
            double far = eye.distanceTo(top);
            if (far > 4 || far >= least) continue;
            BlockHitResult seen = mc.level.clip(new ClipContext(eye, top.add(0, -0.05, 0), ClipContext.Block.OUTLINE, ClipContext.Fluid.NONE, me));
            if (seen.getType() != HitResult.Type.BLOCK || !seen.getBlockPos().equals(one.below())) continue;
            least = far;
            best = new BlockHitResult(top, Direction.UP, one.below().immutable(), false);
        }
        return best;
    }

    private static boolean open(Minecraft mc, BlockPos at) {
        BlockState state = mc.level.getBlockState(at);
        return state.canBeReplaced() && state.getFluidState().isEmpty();
    }

    private static boolean twoWide(Minecraft mc, LocalPlayer me, BlockPos at) {
        Vec3 way = Vec3.atCenterOf(at).subtract(me.getEyePosition());
        BlockPos next = at.relative(Direction.getApproximateNearest(way.x, 0, way.z));
        return open(mc, next) && mc.level.getBlockState(next.below()).isSolidRender();
    }

    static List<Plan.Make> recipes(Minecraft mc) {
        List<Plan.Make> out = new ArrayList<>();
        if (mc.getSingleplayerServer() == null) return out;
        for (RecipeHolder<?> holder : mc.getSingleplayerServer().getRecipeManager().getRecipes()) {
            switch (holder.value()) {
                case ShapedRecipe r -> add(out, r.assemble(CraftingInput.EMPTY), r.getIngredients().stream().flatMap(Optional::stream).toList(), r.getWidth() > 2 || r.getHeight() > 2, false, r);
                case ShapelessRecipe r -> add(out, r.assemble(CraftingInput.EMPTY), r.placementInfo().ingredients(), r.placementInfo().ingredients().size() > 4, false, r);
                case SmeltingRecipe r -> {
                    if (r.input().items().noneMatch(i -> i.value().getDefaultInstance().isDamageableItem())) add(out, r.assemble(new SingleRecipeInput(ItemStack.EMPTY)), List.of(r.input()), false, true, r);
                }
                default -> {}
            }
        }
        return out;
    }

    private static void add(List<Plan.Make> out, ItemStack result, List<Ingredient> parts, boolean table, boolean smelt, Object recipe) {
        if (!result.isEmpty()) out.add(new Plan.Make(id(result), result.getCount(), parts.stream().map(Hands::names).toList(), table, smelt, recipe));
    }

    private static List<String> names(Ingredient part) {
        return part.items().map(i -> BuiltInRegistries.ITEM.getKey(i.value()).getPath()).toList();
    }

    static List<List<String>> cells(Plan.Make make, int wide) {
        List<List<String>> out = new ArrayList<>();
        for (int i = 0; i < wide * wide; i++) out.add(List.of());
        if (make.recipe() instanceof ShapedRecipe r) {
            for (int i = 0; i < r.getIngredients().size(); i++) {
                int at = i / r.getWidth() * wide + i % r.getWidth();
                r.getIngredients().get(i).ifPresent(part -> out.set(at, names(part)));
            }
        } else for (int i = 0; i < make.parts().size(); i++) out.set(i, make.parts().get(i));
        return out;
    }
}
