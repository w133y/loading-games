package com.w1z4r_d.loadinggames;

import com.mojang.blaze3d.vertex.PoseStack;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import com.w1z4r_d.loadinggames.mixin.LoadingOverlayColors;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.network.chat.Component;

/** Small icon in the corner of the title screen. For 1.18.2 to 1.19.2. */
public final class MinigameIcon extends Button {
    MinigameIcon(int screenWidth, int screenHeight) {
        // 1.18.2 has no Component.literal.
        super(IconPicture.left(screenWidth), IconPicture.top(screenHeight), IconPicture.SIZE, IconPicture.SIZE,
                Component.nullToEmpty(LoadingGames.iconName()), button -> LoadingGamesClient.openOrClose(),
                (button, pose, x, y) -> Minecraft.getInstance().screen.renderTooltip(pose, button.getMessage(), x, y));
    }

    @Override
    public void renderButton(PoseStack pose, int mouseX, int mouseY, float partialTick) {
        var isBlack = (LoadingOverlayColors.loadinggames$background().getAsInt() & 0xFFFFFF) == 0;
        IconPicture.draw((left, top, right, bottom, color) -> fill(pose, left, top, right, bottom, color),
                x, y, isHoveredOrFocused(), alpha, isBlack);
        if (isHoveredOrFocused()) {
            renderToolTip(pose, mouseX, mouseY);
        }
    }
}
