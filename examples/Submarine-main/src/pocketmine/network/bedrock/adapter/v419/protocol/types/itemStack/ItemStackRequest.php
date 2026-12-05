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

namespace pocketmine\network\bedrock\adapter\v419\protocol\types\itemStack;

use InvalidArgumentException;
use pocketmine\network\bedrock\protocol\DataPacket;
use function count;

class ItemStackRequest extends \pocketmine\network\bedrock\adapter\v422\protocol\types\itemStack\ItemStackRequest{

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
	}

	public function write(DataPacket $out) : void{
		$out->putVarInt($this->requestId);

		$out->putUnsignedVarInt(count($this->actions));
		foreach($this->actions as $action){
			$actionId = $action->getActionId();
			if($actionId === parent::ACTION_MINE_BLOCK){
				throw new InvalidArgumentException("Unsupported action ID for protocol 419: {$actionId}");
			}elseif($actionId > parent::ACTION_MINE_BLOCK){
				--$actionId;
			}

			$out->putByte($actionId);
			$action->encode($out);
		}
	}
}