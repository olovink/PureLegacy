<?php

/**
 * 
 * 
 *  ___               _     _____                       
 * |  _ \            ( )_ _(_   _)                      
 * | (_) )  _     _  |  _)_) | |    __    _ _  ___ ___  
 * |    / / _ \ / _ \| | | | | |  / __ \/ _  )  _   _  \
 * | |\ \( (_) ) (_) ) |_| | | | (  ___/ (_| | ( ) ( ) |
 * (_) (_)\___/ \___/ \__)_) (_)  \____)\__ _)_) (_) (_)                                 
 * 
 * This program is private software. No license required.
 * Publication of this program is forbidden and will be punished.
 * 
 * @author RootiTeam
 * @link https://github.com/RootiTeam
 * @author David Minaev
 * @link https://github.com/ddosnikgit
 * 
 * 
 */

declare(strict_types=1);

namespace pocketmine;

use function define;
use function defined;

// composer autoload doesn't use require_once and also pthreads can inherit things
if(defined('pocketmine\_CORE_CONSTANTS_INCLUDED')){
    return;
}

if(\Phar::running(true) !== ""){
    define('pocketmine\PATH', \Phar::running(true) . "/");
}else{
    define('pocketmine\PATH', realpath(getcwd()) . DIRECTORY_SEPARATOR);
}

define('pocketmine\_CORE_CONSTANTS_INCLUDED', true);
define('pocketmine\START_TIME', microtime(true));
define('pocketmine\RESOURCE_PATH', \pocketmine\PATH . 'resources/');
@define("ENDIANNESS", (pack("d", 1) === "\77\360\0\0\0\0\0\0" ? 0x00 : 0x01));
@define("INT32_MIN", -0x80000000);
@define("INT32_MAX", 0x7fffffff);
@define("INT32_MASK", is_int(0xffffffff) ? 0xffffffff : -1);