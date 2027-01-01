package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.network.chat.Component;

/** Small icon in the corner of the title screen. For 1.20 to 1.21.8. */
public final class MinigameIcon extends Button {
    MinigameIcon(int screenWidth, int screenHeight) {
        super(IconPicture.left(screenWidth), IconPicture.top(screenHeight), IconPicture.SIZE, IconPicture.SIZE,
                Component.literal(LoadingGames.iconName()), button -> LoadingGamesClient.openOrClose(), DEFAULT_NARRATION);
        setTooltip(Tooltip.create(getMessage()));
    }

    @Override
    protected void renderWidget(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
        IconPicture.draw(graphics::fill, getX(), getY(), isHoveredOrFocused(), alpha,
                Minecraft.getInstance().options.darkMojangStudiosBackground().get());
    }
}
