<?php

/*
 *
 *                            __  __ _
 *     /\                    |  \/  (_)
 *    /  \   __ _ _   _  __ _| \  / |_ _ __   ___
 *   / /\ \ / _` | | | |/ _` | |\/| | | '_ \ / _ \
 *  / ____ \ (_| | |_| | (_| | |  | | | | | |  __/
 * /_/    \_\__, |\__,_|\__,_|_|  |_|_|_| |_|\___|
 *             | |
 *             |_|
 *
 * This program is private software. No license required.
 * Publication of this program is forbidden and will be punished.
 *
 * @author GreenWix Project
 * @link https://www.greenwix.fun
 *
 *
*/

declare(strict_types=1);

namespace pocketmine\network\bedrock\adapter\v545\protocol;

use pocketmine\item\Item;
use pocketmine\network\bedrock\adapter\v557\palette\ItemPalette as ItemPalette557;

trait PacketTrait{

    public function putRecipeIngredient(Item $item) : void{
        if($item->isNull()){
            $this->putVarInt(0);
        }else{
            if($item->hasAnyDamageValue()){
                [$netId, ] = ItemPalette557::getRuntimeFromLegacyId($item->getId(), 0);
                $netData = 0x7fff;
            }else{
                [$netId, $netData] = ItemPalette557::getRuntimeFromLegacyId($item->getId(), $item->getDamage());
            }
            $this->putVarInt($netId);
            $this->putVarInt($netData);
            $this->putVarInt($item->getCount());
        }
    }

    public function getRecipeIngredient() : Item{
        $netId = $this->getVarInt();
        if($netId === 0){
            return Item::air();
        }

        $netData = $this->getVarInt();
        [$id, $meta] = ItemPalette557::getLegacyFromRuntimeId($netId, $netData);
        $cnt = $this->getVarInt();
        return Item::get($id, $meta, $cnt);
    }
}