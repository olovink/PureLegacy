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

namespace pocketmine\network\bedrock\adapter\v582\protocol;

class EmotePacket extends \pocketmine\network\bedrock\protocol\EmotePacket{

	public function decodePayload(){
		$this->actorRuntimeId = $this->getActorRuntimeId();
		$this->emoteId = $this->getString();
		$this->flags = $this->getByte();

		$this->xboxUserId = "";
		$this->platformChatId = "";
	}

	public function encodePayload(){
		$this->putActorRuntimeId($this->actorRuntimeId);
		$this->putString($this->emoteId);
		$this->putByte($this->flags);
	}
}