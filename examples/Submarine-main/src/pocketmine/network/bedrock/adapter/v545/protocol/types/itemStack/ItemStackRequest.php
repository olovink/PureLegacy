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

namespace pocketmine\network\bedrock\adapter\v545\protocol\types\itemStack;

use pocketmine\network\bedrock\protocol\DataPacket;
use pocketmine\network\bedrock\protocol\types\itemStack\StackRequestAction;
use function count;

class ItemStackRequest extends \pocketmine\network\bedrock\protocol\types\itemStack\ItemStackRequest{

	public function read(DataPacket $in) : void{
		$this->requestId = $in->getVarInt();

		$this->actions = [];
		for($i = 0, $actionCount = $in->getUnsignedVarInt(); $i < $actionCount; ++$i){
			$actionType = $in->getByte();
			$action = $this->getActionById($actionType);
			if($action === null){
				continue;
			}

			$action->decode($in);
			$this->actions[] = $action;
		}

		$this->filterStrings = [];
		for($i = 0, $stringsCount = $in->getUnsignedVarInt(); $i < $stringsCount; ++$i){
			$this->filterStrings[] = $in->getString();
		}
	}

	public function write(DataPacket $out) : void{
		$out->putUnsignedVarInt($this->requestId);

		$out->putUnsignedVarInt(count($this->actions));
		foreach($this->actions as $action){
			$out->putByte($action->getActionId());
			$action->encode($out);
		}

		$out->putUnsignedVarInt(count($this->filterStrings));
		foreach($this->filterStrings as $filterString){
			$out->putString($filterString);
		}
	}

	protected function getActionById(int $actionType) : ?StackRequestAction{
		if($actionType === self::ACTION_CRAFT_RECIPE_AUTO){
			return new AutoCraftRecipeStackRequestAction();
		}
		return parent::getActionById($actionType);
	}
}