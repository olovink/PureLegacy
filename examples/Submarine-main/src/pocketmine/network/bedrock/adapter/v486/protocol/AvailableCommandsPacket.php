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

namespace pocketmine\network\bedrock\adapter\v486\protocol;

class AvailableCommandsPacket extends \pocketmine\network\bedrock\adapter\v503\protocol\AvailableCommandsPacket{

	public const ARG_TYPE_INT = 0x01;
	public const ARG_TYPE_FLOAT = 0x03;
	public const ARG_TYPE_VALUE = 0x04;
	public const ARG_TYPE_WILDCARD_INT = 0x05;
	public const ARG_TYPE_OPERATOR = 0x06;
	public const ARG_TYPE_TARGET = 0x07;
	public const ARG_TYPE_WILDCARD_TARGET = 0x08;

	public const ARG_TYPE_FILEPATH = 0x10;

	public const ARG_TYPE_STRING = 0x20;

	public const ARG_TYPE_POSITION = 0x28;

	public const ARG_TYPE_MESSAGE = 0x2c;

	public const ARG_TYPE_RAWTEXT = 0x2e;

	public const ARG_TYPE_JSON = 0x32;

	public const ARG_TYPE_COMMAND = 0x3f;

}