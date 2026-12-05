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

namespace pocketmine\network\bedrock\adapter\v407\protocol;

#include <rules/DataPacket.h>


use pocketmine\inventory\FurnaceRecipe;
use pocketmine\inventory\ShapedRecipe;
use pocketmine\inventory\ShapelessRecipe;
use pocketmine\item\Item;

class CraftingDataPacket extends \pocketmine\network\bedrock\adapter\v448\protocol\CraftingDataPacket {
	use PacketTrait;

	protected function writeEntry($entry, int $index) : void{
		if($entry instanceof ShapelessRecipe){
			$this->putVarInt(self::ENTRY_SHAPELESS);
			$this->writeShapelessRecipe($entry, $index);
		}elseif($entry instanceof ShapedRecipe){
			$this->putVarInt(self::ENTRY_SHAPED);
			$this->writeShapedRecipe($entry, $index);
		}elseif($entry instanceof FurnaceRecipe){
			if(!$entry->getInput()->hasAnyDamageValue()){
				$this->putVarInt(self::ENTRY_FURNACE);
				$this->writeFurnaceRecipe($entry);
			}else{
				$this->putVarInt(self::ENTRY_FURNACE_DATA);
				$this->writeFurnaceRecipeData($entry);
			}
		}else{
			$this->putVarInt(-1);
		}
	}

	protected function writeShapelessRecipe(ShapelessRecipe $recipe, int $networkId) : void{
		$this->putString($recipe->getId()->toString());
		$this->putUnsignedVarInt($recipe->getIngredientCount());
		foreach($recipe->getIngredientList() as $item){
			$this->putRecipeIngredient($item);
		}

		$this->putUnsignedVarInt(1);
		$this->putItemStackWithoutStackId($recipe->getResult());

		$this->putUUID($recipe->getId());
		$this->putString(self::CRAFTING_TAG_CRAFTING_TABLE);

		$this->putVarInt(50); //priority (???)
		$this->putUnsignedVarInt($networkId);
	}

	protected function writeShapedRecipe(ShapedRecipe $recipe, int $networkId) : void{
		$this->putString($recipe->getId()->toString());
		$this->putVarInt($recipe->getWidth());
		$this->putVarInt($recipe->getHeight());

		for($z = 0; $z < $recipe->getHeight(); ++$z){
			for($x = 0; $x < $recipe->getWidth(); ++$x){
				$this->putRecipeIngredient($recipe->getIngredient($x, $z));
			}
		}

		$this->putUnsignedVarInt(1);
		$this->putItemStackWithoutStackId($recipe->getResult());

		$this->putUUID($recipe->getId());
		$this->putString(self::CRAFTING_TAG_CRAFTING_TABLE);

		$this->putVarInt(50); //priority (???)
		$this->putUnsignedVarInt($networkId);
	}

	protected function writeFurnaceRecipe(FurnaceRecipe $recipe) : void{
		$this->putVarInt($recipe->getInput()->getId());
		$this->putItemStackWithoutStackId($recipe->getResult());
		$this->putString(self::CRAFTING_TAG_FURNACE);
	}
	
	protected function writeFurnaceRecipeData(FurnaceRecipe $recipe) : void{
		$this->putVarInt($recipe->getInput()->getId());
		$this->putVarInt($recipe->getInput()->getDamage());
		$this->putItemStackWithoutStackId($recipe->getResult());
		$this->putString(self::CRAFTING_TAG_FURNACE);
	}
}