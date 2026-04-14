port module Ports exposing (closeWs, openWs, wsMessage)

import Json.Decode as D
import Json.Encode as E


port openWs : E.Value -> Cmd msg


port closeWs : () -> Cmd msg


port wsMessage : (D.Value -> msg) -> Sub msg
